//! Translates between events and the document of the area they are kept in.

use std::{collections::BTreeSet, num::NonZeroU16};

use automerge::{ROOT, ScalarValue};
use jiff::civil::Date;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    area_schema as schema,
    birthday::BirthdaySource,
    busy_reason_codec::BusyReasonCodec,
    day_marks::DayMarks,
    document_fields::values,
    edited_value::{edit, edited_in},
    entry_fields::{EntryFields, Fields},
    event::{
        BusyReason, Event, EventContent, EventRecurrence, EventRule, EventSource, EventTime,
        SeriesLink,
    },
    event_draft::{EventEntry, EventVisibility},
    event_time_codec::{EventTimeCodec, from_json, to_json},
    household::{AreaDocument, BusyId, EventId, FeedId, MemberId, Timestamp},
    task::{Recurrence, Rhythm},
    visibility::Visibility,
};

/// Writes and reads events, each field on its own.
#[derive(Debug)]
pub struct EventDocumentMapper;

/// What the private area says about who knows of the event.
const BUSY_ONLY: &str = "busy_only";
const PRIVATE: &str = "private";

/// What another calendar says about the event. One value, so that two devices
/// that read different versions never mix them.
#[derive(Serialize, Deserialize)]
struct StoredServerVersion {
    source: StoredSource,
    title: String,
    place: Option<String>,
    /// As in [`EventTimeCodec`].
    time: String,
    excluded_days: BTreeSet<Date>,
}

#[derive(Serialize, Deserialize)]
struct StoredSeriesLink {
    event_id: String,
    day: Date,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind")]
enum StoredSource {
    Feed {
        feed_id: String,
    },
    #[serde(other)]
    Unknown,
}

impl EventDocumentMapper {
    /// Writes only what differs, so that a change made elsewhere at the same
    /// time is kept, and also what this app does not know. The family area
    /// never gets the block.
    pub fn write(mut area: AreaDocument, entry: &EventEntry) -> AreaDocument {
        let prefix = schema::event_prefix(entry.event.event_id);
        let stored = read_fields(&area, &prefix);
        let mut changes = find_changes(&stored, entry);
        if entry.event.source == EventSource::Mentalibra {
            let days = DayMarks::read(&area, entry.event.event_id, schema::EXCLUDED);
            let wanted = &entry.event.excluded_days;
            changes.extend(DayMarks::find_changes(schema::EXCLUDED, &days, wanted));
        }
        if stored_visibility(&area, entry.event.event_id) != Some(entry.visibility) {
            let visibility = match entry.visibility {
                EventVisibility::Shared => None,
                EventVisibility::BusyOnly => Some(BUSY_ONLY.into()),
                EventVisibility::Private => Some(PRIVATE.into()),
            };
            changes.push((schema::VISIBILITY.into(), visibility));
        }
        // The family area never gets it either.
        let is_busy = entry.visibility == EventVisibility::BusyOnly;
        let reason = if is_busy {
            entry.event.busy_reason
        } else {
            BusyReason::BusyOnly
        };
        if stored_reason(&area, entry.event.event_id) != reason {
            // Written even if it tells nothing: another own device may choose
            // more at the same time.
            let reason = BusyReasonCodec::encode_reason(reason);
            changes.push((schema::BUSY_REASON.into(), Some(reason.into())));
        }
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }

    /// Also if there is none. Not for an event of Mentalibra: that one goes
    /// to the trash.
    pub fn remove(mut area: AreaDocument, event_id: EventId) -> AreaDocument {
        EntryFields::remove(&mut area.document, &schema::event_prefix(event_id));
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
        let fields = read_fields(area, &schema::event_prefix(event_id));
        let visibility = match visibility {
            Visibility::Shared => EventVisibility::Shared,
            Visibility::Private => {
                stored_visibility(area, event_id).unwrap_or(EventVisibility::Private)
            }
        };
        let mut entry = decode(&fields, event_id, visibility)?;
        if entry.event.busy_id.is_some() {
            entry.event.busy_reason = stored_reason(area, event_id);
        }
        if entry.event.source == EventSource::Mentalibra {
            entry.event.excluded_days = DayMarks::read(area, event_id, schema::EXCLUDED);
        }
        Some(entry)
    }
}

/// A birthday fills in whatever nobody has changed.
fn read_fields(area: &AreaDocument, prefix: &str) -> Fields {
    let mut fields = EntryFields::read(&area.document, prefix);
    if let Some(source) = text(&fields, schema::SOURCE).and_then(from_json::<BirthdaySource>) {
        let time = EventTime::AllDay {
            first_day: source.first_day,
            last_day: source.first_day,
        };
        let recurrence = EventRecurrence {
            rule: EventRule::Rhythm(Recurrence {
                start: source.first_day,
                every: NonZeroU16::MIN,
                rhythm: Rhythm::Years,
            }),
            last_date: None,
        };
        let time = edit(&EventTimeCodec::encode(&time, Some(&recurrence)));
        for (field, value) in [(schema::TITLE, edit(&source.title)), (schema::TIME, time)] {
            fields.entry(field.to_owned()).or_insert(value);
        }
    }
    fields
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

/// The least, if two own devices chose at the same time.
fn stored_reason(area: &AreaDocument, event_id: EventId) -> BusyReason {
    let key = format!("{}{}", schema::event_prefix(event_id), schema::BUSY_REASON);
    values(&area.document, &ROOT, &key)
        .map(|(value, _)| BusyReasonCodec::decode_reason(value.as_str().unwrap_or_default()))
        .reduce(|one, other| {
            if one == other {
                one
            } else {
                BusyReason::BusyOnly
            }
        })
        .unwrap_or(BusyReason::BusyOnly)
}

fn decode(fields: &Fields, event_id: EventId, visibility: EventVisibility) -> Option<EventEntry> {
    let stored = fields.get(schema::SERVER_VERSION);
    if let Some((source, content)) = stored.and_then(decode_server_version) {
        return Some(EventEntry {
            visibility,
            event: Event {
                event_id,
                source,
                title: content.title,
                place: content.place,
                time: content.time,
                recurrence: content.recurrence,
                excluded_days: content.excluded_days,
                series: None,
                continues: None,
                person_ids: persons_in(fields),
                busy_id: None,
                busy_reason: BusyReason::BusyOnly,
                created_at: created_at_in(fields).unwrap_or(Timestamp { unix_millis: 0 }),
                trashed_at: None,
            },
        });
    }
    let (time, recurrence) = time_in(fields)?;
    let busy_id = busy_id_in(fields).filter(|_| visibility == EventVisibility::BusyOnly);
    Some(EventEntry {
        visibility,
        event: Event {
            event_id,
            source: EventSource::Mentalibra,
            title: edited(fields, schema::TITLE)?,
            place: edited(fields, schema::PLACE).flatten(),
            time,
            recurrence,
            // Read with those of other devices.
            excluded_days: BTreeSet::new(),
            series: link_in(fields, schema::SERIES),
            continues: link_in(fields, schema::CONTINUES),
            person_ids: persons_in(fields),
            busy_id,
            busy_reason: BusyReason::BusyOnly,
            created_at: created_at_in(fields)?,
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
    match event.source {
        EventSource::Mentalibra => changes.extend(find_edits(stored, event)),
        EventSource::Feed(feed_id) => {
            let version = encode_server_version(feed_id, event);
            if text(stored, schema::SERVER_VERSION) != Some(&version) {
                set(schema::SERVER_VERSION.into(), Some(version.into()));
            }
        }
        // Never overwritten by an app that does not understand it.
        EventSource::Unknown => {}
    }
    let mut set = |field: String, value: Option<ScalarValue>| changes.push((field, value));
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

/// What somebody typed.
fn find_edits(stored: &Fields, event: &Event) -> Vec<(String, Option<ScalarValue>)> {
    let mut changes = Vec::new();
    let mut set = |field: String, value: ScalarValue| changes.push((field, Some(value)));
    if edited(stored, schema::TITLE).as_ref() != Some(&event.title) {
        set(schema::TITLE.into(), edit(&event.title));
    }
    if edited(stored, schema::PLACE).flatten() != event.place {
        set(schema::PLACE.into(), edit(&event.place));
    }
    if time_in(stored) != Some((event.time.clone(), event.recurrence.clone())) {
        let time = EventTimeCodec::encode(&event.time, event.recurrence.as_ref());
        set(schema::TIME.into(), edit(&time));
    }
    if trashed_at_in(stored) != event.trashed_at {
        let at = event.trashed_at.map(|at| at.unix_millis);
        set(schema::TRASHED_AT.into(), edit(&at));
    }
    let links = [
        (schema::SERIES, event.series),
        (schema::CONTINUES, event.continues),
    ];
    for (field, link) in links {
        if link_in(stored, field) != link {
            let link = link.map(|SeriesLink { event_id, day }| {
                let event_id = event_id.to_string();
                to_json(&StoredSeriesLink { event_id, day }).into()
            });
            changes.push((field.into(), link));
        }
    }
    changes
}

fn encode_server_version(feed_id: FeedId, event: &Event) -> String {
    to_json(&StoredServerVersion {
        source: StoredSource::Feed {
            feed_id: feed_id.to_string(),
        },
        title: event.title.clone(),
        place: event.place.clone(),
        time: EventTimeCodec::encode(&event.time, event.recurrence.as_ref()),
        excluded_days: event.excluded_days.clone(),
    })
}

fn decode_server_version(stored: &ScalarValue) -> Option<(EventSource, EventContent)> {
    let StoredServerVersion {
        source,
        title,
        place,
        time,
        excluded_days,
    } = from_json(stored.as_str()?)?;
    let source = match source {
        StoredSource::Feed { feed_id } => EventSource::Feed(FeedId::parse(&feed_id)?),
        StoredSource::Unknown => EventSource::Unknown,
    };
    let (time, recurrence) = EventTimeCodec::decode(&time)?;
    let content = EventContent {
        title,
        place,
        time,
        recurrence,
        excluded_days,
    };
    Some((source, content))
}

fn text<'a>(fields: &'a Fields, field: &str) -> Option<&'a str> {
    match fields.get(field)? {
        ScalarValue::Str(text) => Some(text),
        _ => None,
    }
}

fn edited<T: DeserializeOwned>(fields: &Fields, field: &str) -> Option<T> {
    edited_in(text(fields, field)?)
}

fn time_in(fields: &Fields) -> Option<(EventTime, Option<EventRecurrence>)> {
    EventTimeCodec::decode(&edited::<String>(fields, schema::TIME)?)
}

fn link_in(fields: &Fields, field: &str) -> Option<SeriesLink> {
    let StoredSeriesLink { event_id, day } = from_json(text(fields, field)?)?;
    let event_id = EventId::parse(&event_id)?;
    Some(SeriesLink { event_id, day })
}

fn trashed_at_in(fields: &Fields) -> Option<Timestamp> {
    let unix_millis = edited::<Option<i64>>(fields, schema::TRASHED_AT)??;
    Some(Timestamp { unix_millis })
}

fn created_at_in(fields: &Fields) -> Option<Timestamp> {
    let unix_millis = fields.get(schema::CREATED_AT)?.as_i64()?;
    Some(Timestamp { unix_millis })
}

fn busy_id_in(fields: &Fields) -> Option<BusyId> {
    BusyId::parse(text(fields, schema::BUSY_ID)?)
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
    use crate::{
        event::{BusyCategory, test_data::*},
        feed::test_data::FEED_ID,
        household::AreaId,
    };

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

    fn from_feed() -> EventEntry {
        let event = Event {
            source: EventSource::Feed(FEED_ID),
            series: None,
            continues: None,
            busy_id: None,
            ..full_event()
        };
        entry(event, EventVisibility::Shared)
    }

    fn list_shared(area: &AreaDocument) -> Vec<EventEntry> {
        EventDocumentMapper::list(area, Visibility::Shared)
    }

    #[test]
    fn an_event_of_a_feed_is_kept_as_one_value_and_always_as_the_feed_has_it() {
        let changed = EventEntry {
            event: Event {
                title: "Judo".into(),
                place: None,
                recurrence: None,
                excluded_days: BTreeSet::new(),
                person_ids: BTreeSet::new(),
                ..from_feed().event
            },
            ..from_feed()
        };
        let mut area = area();
        for entry in [from_feed(), changed, from_feed()] {
            area = EventDocumentMapper::write(area, &entry);
            assert_eq!(list_shared(&area), [entry]);
        }
        let heads = area.document.get_heads();
        area = EventDocumentMapper::write(area, &from_feed());
        assert_eq!(area.document.get_heads(), heads);

        // Whatever another device types next to it does not count.
        put(&mut area, schema::TITLE, edit(&"forged"));
        put(&mut area, schema::TRASHED_AT, edit(&Some(1)));
        assert_eq!(list_shared(&area), [from_feed()]);

        area = EventDocumentMapper::remove(area, full_event().event_id);
        let prefix = schema::event_prefix(full_event().event_id);
        assert!(EntryFields::read(&area.document, &prefix).is_empty());
    }

    /// One device removes it while the other gets a new version.
    #[test]
    fn a_new_version_survives_a_removal_as_a_whole() {
        let mut one = EventDocumentMapper::write(area(), &from_feed());
        one.document.commit();
        let mut other = AreaDocument {
            document: one.document.fork(),
            ..one
        };
        let mut changed = from_feed();
        changed.event.title = "Judo".into();
        other = EventDocumentMapper::write(other, &changed);
        one = EventDocumentMapper::remove(one, full_event().event_id);
        one.document.merge(&mut other.document).unwrap();
        let left = list_shared(&one).remove(0).event;
        assert_eq!(left.title, "Judo");
        assert_eq!(left.source, EventSource::Feed(FEED_ID));
        assert_eq!(left.time, full_event().time);
        assert_eq!(left.created_at, Timestamp { unix_millis: 0 });
    }

    #[test]
    fn a_source_of_a_newer_app_is_shown_and_left_alone() {
        let mut area = EventDocumentMapper::write(area(), &from_feed());
        let read = |area: &AreaDocument| {
            let prefix = schema::event_prefix(full_event().event_id);
            EntryFields::read(&area.document, &prefix)[schema::SERVER_VERSION].clone()
        };
        let newer = read(&area).as_str().unwrap().replace("Feed", "Newer");
        put(&mut area, schema::SERVER_VERSION, newer.as_str());
        let mut entry = list_shared(&area).remove(0);
        assert_eq!(entry.event.source, EventSource::Unknown);
        assert_eq!(entry.event.title, full_event().title);
        entry.event.title = "Judo".into();
        let mut area = EventDocumentMapper::write(area, &entry);
        assert_eq!(read(&area).as_str(), Some(newer.as_str()));
        assert_eq!(list_shared(&area)[0].event.title, full_event().title);

        put(&mut area, schema::SERVER_VERSION, "{}");
        assert_eq!(list_shared(&area), []);
    }

    #[test]
    fn saving_the_same_again_changes_nothing() {
        let mut area = EventDocumentMapper::write(area(), &full());
        let heads = area.document.get_heads();
        let mut area = EventDocumentMapper::write(area, &full());
        assert_eq!(area.document.get_heads(), heads);
    }

    fn with_reason(busy_reason: BusyReason) -> EventEntry {
        let event = Event {
            busy_reason,
            ..full_event()
        };
        entry(event, EventVisibility::BusyOnly)
    }

    #[test]
    fn a_reason_comes_back_and_is_gone_with_the_block() {
        let sport = BusyReason::Category(BusyCategory::Sport);
        let mut area = area();
        for reason in [sport, BusyReason::Title, BusyReason::BusyOnly, sport] {
            area = EventDocumentMapper::write(area, &with_reason(reason));
            assert_eq!(list(&area), [with_reason(reason)]);
        }
        let private = entry(with_reason(sport).event, EventVisibility::Private);
        area = EventDocumentMapper::write(area, &private);
        assert_eq!(list(&area)[0].event.busy_reason, BusyReason::BusyOnly);
        let visible = [(schema::VISIBILITY.to_owned(), Some(BUSY_ONLY.into()))];
        let prefix = schema::event_prefix(full_event().event_id);
        EntryFields::write(&mut area.document, &prefix, visible);
        assert_eq!(list(&area)[0].event.busy_reason, BusyReason::BusyOnly);
    }

    /// Two own devices choose without knowing of each other.
    #[test]
    fn the_others_see_nothing_of_a_reason_that_is_in_doubt() {
        let sport = BusyReason::Category(BusyCategory::Sport);
        let merge = |[first, second]: [BusyReason; 2]| {
            let mut one = EventDocumentMapper::write(area(), &with_reason(BusyReason::Title));
            one.document.commit();
            let other = AreaDocument {
                document: one.document.fork(),
                ..one
            };
            let mut one = EventDocumentMapper::write(one, &with_reason(first));
            let mut other = EventDocumentMapper::write(other, &with_reason(second));
            one.document.merge(&mut other.document).unwrap();
            list(&one).remove(0).event.busy_reason
        };
        assert_eq!(merge([sport, BusyReason::BusyOnly]), BusyReason::BusyOnly);
        assert_eq!(merge([BusyReason::BusyOnly, sport]), BusyReason::BusyOnly);
        assert_eq!(merge([sport, sport]), sport);
        // Whoever chose nothing new does not stand in the way.
        assert_eq!(merge([BusyReason::Title, sport]), sport);
    }

    #[test]
    fn the_family_area_never_has_a_block_of_an_event() {
        let event = Event {
            busy_reason: BusyReason::Title,
            ..full_event()
        };
        let shared = entry(event, EventVisibility::Shared);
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

    /// Two devices change the excluded days of the same event at once.
    fn merge_excluded_days(before: &[Date], first: &[Date], second: &[Date]) -> BTreeSet<Date> {
        let excluding = |days: &[Date]| {
            let event = Event {
                excluded_days: days.iter().copied().collect(),
                ..full_event()
            };
            entry(event, EventVisibility::BusyOnly)
        };
        let mut one = EventDocumentMapper::write(area(), &excluding(before));
        let other = AreaDocument {
            document: one.document.fork(),
            ..one
        };
        one = EventDocumentMapper::write(one, &excluding(first));
        let mut other = EventDocumentMapper::write(other, &excluding(second));
        one.document.merge(&mut other.document).unwrap();
        list(&one).remove(0).event.excluded_days
    }

    #[test]
    fn a_day_comes_back_only_if_no_other_device_excluded_it_meanwhile() {
        let next = date(2027, 1, 12);
        let both = BTreeSet::from([DAY, next]);
        assert_eq!(merge_excluded_days(&[], &[DAY], &[next]), both);
        assert_eq!(
            merge_excluded_days(&[DAY, next], &[next], &[DAY]),
            BTreeSet::new()
        );
        // One cancelled the day and undid it, the other put an event there.
        let mut one = EventDocumentMapper::write(area(), &full());
        let field = format!("{}{DAY}", schema::EXCLUDED);
        for wins in [true, false] {
            let mut other = AreaDocument {
                document: one.document.fork(),
                ..one
            };
            put(&mut one, &field, edit(&wins));
            put(&mut other, &field, edit(&!wins));
            one.document.merge(&mut other.document).unwrap();
            assert!(list(&one)[0].event.excluded_days.contains(&DAY));
        }
        let mut included = list(&one).remove(0);
        included.event.excluded_days.remove(&DAY);
        one = EventDocumentMapper::write(one, &included);
        assert_eq!(list(&one), [included]);
    }

    #[test]
    fn a_series_that_a_newer_app_names_in_another_way_stays() {
        let mut area = EventDocumentMapper::write(area(), &full());
        put(
            &mut area,
            schema::SERIES,
            r#"{"event_id":"x","day":"2027-01-06"}"#,
        );
        let unknown = list(&area).remove(0);
        assert_eq!(unknown.event.series, None);
        let heads = area.document.get_heads();
        let mut area = EventDocumentMapper::write(area, &unknown);
        assert_eq!(area.document.get_heads(), heads);
        area = EventDocumentMapper::write(area, &full());
        assert_eq!(list(&area), [full()]);
    }
}
