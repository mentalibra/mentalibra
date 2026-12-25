//! Translates between events and the document of the area they are kept in.

use std::collections::BTreeSet;

use automerge::{ROOT, ScalarValue};
use jiff::civil::Date;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    area_schema as schema,
    document_fields::values,
    entry_fields::{EntryFields, Fields},
    event::{Event, EventRecurrence, EventTime},
    event_draft::{EventEntry, EventVisibility},
    event_time_codec::{EventTimeCodec, from_json, to_json},
    household::{AreaDocument, BusyId, EventId, MemberId, Timestamp},
    visibility::Visibility,
};

/// Writes and reads events, each field on its own.
#[derive(Debug)]
pub struct EventDocumentMapper;

/// What the private area says about who knows of the event.
const BUSY_ONLY: &str = "busy_only";
const PRIVATE: &str = "private";

/// A value somebody typed. A newer app also notes here what it was based on.
#[derive(Serialize, Deserialize)]
struct EditedValue<T> {
    value: T,
}

impl EventDocumentMapper {
    /// Writes only what differs, so that a change made elsewhere at the same
    /// time is kept, and also what this app does not know. The family area
    /// never gets the block.
    pub fn write(mut area: AreaDocument, entry: &EventEntry) -> AreaDocument {
        let prefix = schema::event_prefix(entry.event.event_id);
        let stored = EntryFields::read(&area.document, &prefix);
        let mut changes = find_changes(&stored, entry);
        // Whoever changes the time says once more who may know of it: another
        // own device may let others see the old one at the same time.
        let has_new_time = changes.iter().any(|(field, _)| field == schema::TIME);
        let is_private = entry.visibility != EventVisibility::Shared;
        let stored_visibility = stored_visibility(&area, entry.event.event_id);
        if stored_visibility != Some(entry.visibility) || has_new_time && is_private {
            let visibility = match entry.visibility {
                EventVisibility::Shared => None,
                EventVisibility::BusyOnly => Some(BUSY_ONLY.into()),
                EventVisibility::Private => Some(PRIVATE.into()),
            };
            changes.push((schema::VISIBILITY.into(), visibility));
        }
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }

    /// Every event with a readable title and time, ordered by identifier.
    pub fn list(area: &AreaDocument, visibility: Visibility) -> Vec<EventEntry> {
        EntryFields::list_ids(&area.document, schema::EVENT)
            .iter()
            .filter_map(|id| Self::find(area, EventId::parse(id)?, visibility))
            .collect()
    }

    /// `None` if it is not there, or without a readable title or time.
    pub fn find(
        area: &AreaDocument,
        event_id: EventId,
        visibility: Visibility,
    ) -> Option<EventEntry> {
        let fields = EntryFields::read(&area.document, &schema::event_prefix(event_id));
        let visibility = match visibility {
            Visibility::Shared => EventVisibility::Shared,
            Visibility::Private => {
                stored_visibility(area, event_id).unwrap_or(EventVisibility::Private)
            }
        };
        decode(&fields, event_id, visibility)
    }
}

/// Two own devices may have decided at the same time. Then the event is
/// private: a block can be added later, but nobody forgets one.
fn stored_visibility(area: &AreaDocument, event_id: EventId) -> Option<EventVisibility> {
    let key = format!("{}{}", schema::event_prefix(event_id), schema::VISIBILITY);
    values(&area.document, &ROOT, &key)
        .map(|(value, _)| match value.as_str() {
            Some(BUSY_ONLY) => EventVisibility::BusyOnly,
            _ => EventVisibility::Private,
        })
        .reduce(|one, other| {
            if one == other {
                one
            } else {
                EventVisibility::Private
            }
        })
}

fn decode(fields: &Fields, event_id: EventId, visibility: EventVisibility) -> Option<EventEntry> {
    let (time, recurrence) = time_in(fields)?;
    let busy_id = busy_id_in(fields).filter(|_| visibility == EventVisibility::BusyOnly);
    Some(EventEntry {
        visibility,
        event: Event {
            event_id,
            title: edited(fields, schema::TITLE)?,
            place: edited(fields, schema::PLACE).flatten(),
            time,
            recurrence,
            excluded_days: excluded_days_in(fields),
            person_ids: persons_in(fields),
            busy_id,
            created_at: Timestamp {
                unix_millis: fields.get(schema::CREATED_AT)?.as_i64()?,
            },
            trashed_at: trashed_at_in(fields),
        },
    })
}

/// The fields to write, `None` for those to remove.
fn find_changes(stored: &Fields, entry: &EventEntry) -> Vec<(String, Option<ScalarValue>)> {
    let event = &entry.event;
    let mut changes = Vec::new();
    let mut set = |field: String, value: Option<ScalarValue>| changes.push((field, value));
    if !stored.contains_key(schema::CREATED_AT) {
        let created_at = event.created_at.unix_millis;
        set(schema::CREATED_AT.into(), Some(created_at.into()));
    }
    if edited(stored, schema::TITLE).as_ref() != Some(&event.title) {
        set(schema::TITLE.into(), Some(edit(&event.title)));
    }
    if edited(stored, schema::PLACE).flatten() != event.place {
        set(schema::PLACE.into(), Some(edit(&event.place)));
    }
    if time_in(stored) != Some((event.time.clone(), event.recurrence.clone())) {
        let time = EventTimeCodec::encode(&event.time, event.recurrence.as_ref());
        set(schema::TIME.into(), Some(edit(&time)));
    }
    if trashed_at_in(stored) != event.trashed_at {
        let at = event.trashed_at.map(|at| at.unix_millis);
        set(schema::TRASHED_AT.into(), Some(edit(&at)));
    }
    for day in event.excluded_days.difference(&excluded_days_in(stored)) {
        set(format!("{}{day}", schema::EXCLUDED), Some(edit(&true)));
    }
    let persons = persons_in(stored);
    for removed in persons.difference(&event.person_ids) {
        set(format!("{}{removed}", schema::PERSON), None);
    }
    for added in event.person_ids.difference(&persons) {
        set(format!("{}{added}", schema::PERSON), Some(true.into()));
    }
    let is_private = entry.visibility != EventVisibility::Shared;
    let busy_id = event.busy_id.filter(|_| is_private);
    if busy_id_in(stored) != busy_id {
        let value = busy_id.map(|busy_id| busy_id.to_string().into());
        set(schema::BUSY_ID.into(), value);
    }
    changes
}

fn edit(value: &impl Serialize) -> ScalarValue {
    to_json(&EditedValue { value }).into()
}

fn text<'a>(fields: &'a Fields, field: &str) -> Option<&'a str> {
    match fields.get(field)? {
        ScalarValue::Str(text) => Some(text),
        _ => None,
    }
}

fn edited<T: DeserializeOwned>(fields: &Fields, field: &str) -> Option<T> {
    let EditedValue { value } = from_json(text(fields, field)?)?;
    Some(value)
}

fn time_in(fields: &Fields) -> Option<(EventTime, Option<EventRecurrence>)> {
    EventTimeCodec::decode(&edited::<String>(fields, schema::TIME)?)
}

fn trashed_at_in(fields: &Fields) -> Option<Timestamp> {
    let unix_millis = edited::<Option<i64>>(fields, schema::TRASHED_AT)??;
    Some(Timestamp { unix_millis })
}

fn busy_id_in(fields: &Fields) -> Option<BusyId> {
    BusyId::parse(text(fields, schema::BUSY_ID)?)
}

fn excluded_days_in(fields: &Fields) -> BTreeSet<Date> {
    fields
        .keys()
        .filter(|field| edited(fields, field) == Some(true))
        .filter_map(|field| field.strip_prefix(schema::EXCLUDED)?.parse().ok())
        .collect()
}

fn persons_in(fields: &Fields) -> BTreeSet<MemberId> {
    fields
        .iter()
        .filter(|(_, value)| value.as_bool() == Some(true))
        .filter_map(|(field, _)| MemberId::parse(field.strip_prefix(schema::PERSON)?))
        .collect()
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ReadDoc};
    use jiff::civil::date;

    use super::*;
    use crate::{event::test_data::*, household::AreaId};

    fn area() -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        }
    }

    fn entry(event: Event, visibility: EventVisibility) -> EventEntry {
        EventEntry { event, visibility }
    }

    fn full() -> EventEntry {
        entry(full_event(), EventVisibility::BusyOnly)
    }

    const PRIVATE: Visibility = Visibility::Private;

    fn list(area: &AreaDocument) -> Vec<EventEntry> {
        EventDocumentMapper::list(area, PRIVATE)
    }

    fn put(area: &mut AreaDocument, field: &str, value: impl Into<ScalarValue>) {
        let prefix = schema::event_prefix(full_event().event_id);
        let change = [(field.to_owned(), Some(value.into()))];
        EntryFields::write(&mut area.document, &prefix, change);
    }

    #[test]
    fn an_event_comes_back_with_everything_and_after_every_change() {
        let trashed = Event {
            trashed_at: Some(Timestamp { unix_millis: 9 }),
            ..full_event()
        };
        let other_block = Event {
            busy_id: Some(BusyId::from_bytes([8; 16])),
            person_ids: BTreeSet::from([MemberId::from_bytes([4; 16])]),
            title: "Judo".into(),
            time: whole_days(DAY, DAY),
            recurrence: None,
            // What is excluded once stays so.
            ..full_event()
        };
        let mut area = area();
        for event in [full_event(), trashed, other_block, full_event()] {
            let entry = entry(event, EventVisibility::BusyOnly);
            area = EventDocumentMapper::write(area, &entry);
            assert_eq!(list(&area), std::slice::from_ref(&entry));
        }
        let private = entry(
            Event {
                place: None,
                busy_id: None,
                ..full_event()
            },
            EventVisibility::Private,
        );
        let area = EventDocumentMapper::write(area, &private);
        assert_eq!(list(&area), [private]);
    }

    #[test]
    fn saving_the_same_again_changes_nothing() {
        let mut area = EventDocumentMapper::write(area(), &full());
        let heads = area.document.get_heads();
        let mut area = EventDocumentMapper::write(area, &full());
        assert_eq!(area.document.get_heads(), heads);
    }

    #[test]
    fn the_family_area_never_has_a_block_of_an_event() {
        let shared = entry(full_event(), EventVisibility::Shared);
        let mut area = EventDocumentMapper::write(area(), &shared);
        let expected = entry(
            Event {
                busy_id: None,
                ..full_event()
            },
            EventVisibility::Shared,
        );
        let list = |area: &AreaDocument| EventDocumentMapper::list(area, Visibility::Shared);
        assert_eq!(list(&area), std::slice::from_ref(&expected));
        assert!(
            !area
                .document
                .keys(automerge::ROOT)
                .any(|key| key.contains("busy"))
        );
        // Another member writes one there.
        put(
            &mut area,
            schema::BUSY_ID,
            BusyId::from_bytes([9; 16]).to_string(),
        );
        assert_eq!(list(&area), [expected]);
    }

    #[test]
    fn two_devices_change_different_fields_at_once() {
        let mut one = EventDocumentMapper::write(area(), &full());
        let mut other = AreaDocument {
            document: one.document.fork(),
            ..one
        };
        let judo = Event {
            title: "Judo".into(),
            ..full_event()
        };
        let later = Event {
            time: afternoon(date(2027, 1, 12)),
            recurrence: None,
            ..full_event()
        };
        one = EventDocumentMapper::write(one, &entry(judo, EventVisibility::BusyOnly));
        other = EventDocumentMapper::write(other, &entry(later.clone(), EventVisibility::BusyOnly));
        one.document.merge(&mut other.document).unwrap();
        let both = Event {
            title: "Judo".into(),
            ..later
        };
        assert_eq!(list(&one), [entry(both, EventVisibility::BusyOnly)]);
    }

    #[test]
    fn what_a_newer_app_wrote_survives_an_edit() {
        let mut area = EventDocumentMapper::write(area(), &full());
        put(&mut area, "server_version", "something");
        put(
            &mut area,
            "title",
            r#"{"value":"Gymnastics","based_on":["Sports"]}"#,
        );
        assert_eq!(list(&area), [full()]);
        let moved = Event {
            place: Some("Park".into()),
            ..full_event()
        };
        let area = EventDocumentMapper::write(area, &entry(moved, EventVisibility::BusyOnly));
        let prefix = schema::event_prefix(full_event().event_id);
        let fields = EntryFields::read(&area.document, &prefix);
        assert_eq!(text(&fields, "server_version"), Some("something"));
        assert!(text(&fields, "title").unwrap().contains("Sports"));
    }

    #[test]
    fn an_event_that_cannot_be_read_is_left_out() {
        for (field, value) in [
            (schema::TITLE, ScalarValue::from("Gymnastics")),
            (schema::TITLE, 1.into()),
            (schema::TIME, r#"{"value":"moon"}"#.into()),
            (schema::CREATED_AT, "yesterday".into()),
        ] {
            let mut area = EventDocumentMapper::write(area(), &full());
            put(&mut area, field, value);
            assert_eq!(list(&area), [], "{field}");
        }
        // Whatever can be missing is.
        let mut area = EventDocumentMapper::write(area(), &full());
        for field in [
            schema::PLACE,
            schema::TRASHED_AT,
            "excluded:2027-02-30",
            "person:x",
        ] {
            put(&mut area, field, true);
        }
        let expected = Event {
            place: None,
            ..full_event()
        };
        assert_eq!(list(&area), [entry(expected, EventVisibility::BusyOnly)]);
        put(&mut area, "excluded:2027-01-12", r#"{"value":false}"#);
        assert_eq!(list(&area)[0].event.excluded_days, BTreeSet::new());
    }

    #[test]
    fn identifiers_in_another_spelling_are_no_events() {
        let mut area = area();
        for id in ["", "1", &"A".repeat(32)] {
            let change = [("title".into(), Some(r#"{"value":"x"}"#.into()))];
            EntryFields::write(&mut area.document, &format!("event:{id}:"), change);
        }
        assert_eq!(list(&area), []);
    }

    #[test]
    fn a_person_who_is_not_marked_does_not_take_part() {
        let mut area = EventDocumentMapper::write(area(), &full());
        let person = MemberId::from_bytes([8; 16]);
        put(&mut area, &format!("{}{person}", schema::PERSON), false);
        assert_eq!(list(&area), [full()]);
    }

    #[test]
    fn an_event_is_private_unless_it_clearly_says_otherwise() {
        let mut area = EventDocumentMapper::write(area(), &full());
        for value in [ScalarValue::from("a newer way"), ScalarValue::Int(1)] {
            put(&mut area, schema::VISIBILITY, value);
            let [found] = &list(&area)[..] else {
                panic!("it is there")
            };
            assert_eq!(found.visibility, EventVisibility::Private);
            assert_eq!(found.event.busy_id, None);
        }
        let prefix = schema::event_prefix(full_event().event_id);
        let gone = [(schema::VISIBILITY.to_owned(), None)];
        EntryFields::write(&mut area.document, &prefix, gone);
        assert_eq!(list(&area)[0].visibility, EventVisibility::Private);
        let area = EventDocumentMapper::write(area, &full());
        assert_eq!(list(&area), [full()]);
    }
}
