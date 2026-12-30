//! Translates between feeds and the document of the area they are kept in.

use std::collections::BTreeSet;

use automerge::{ROOT, ScalarValue};

use crate::{
    area_schema as schema,
    document_fields::values,
    entry_fields::{EntryFields, Fields},
    feed::Feed,
    household::{AreaDocument, FeedId, MemberId, Timestamp},
    visibility::Visibility,
};

/// Writes and reads feeds, each field on its own.
#[derive(Debug)]
pub struct FeedDocumentMapper;

impl FeedDocumentMapper {
    /// Writes only what differs. A removed feed stays removed.
    pub fn write(mut area: AreaDocument, feed: &Feed) -> AreaDocument {
        let prefix = schema::feed_prefix(feed.feed_id);
        let stored = EntryFields::read(&area.document, &prefix);
        let single: [(&str, ScalarValue); 4] = [
            (schema::NAME, feed.name.as_str().into()),
            (schema::URL, feed.url.as_str().into()),
            (schema::IS_REMINDING, feed.is_reminding.into()),
            (schema::WAS_EMPTY, feed.was_empty.into()),
        ];
        let single = single
            .into_iter()
            .filter(|(field, value)| stored.get(*field) != Some(value))
            .map(|(field, value)| (field.to_owned(), Some(value)));
        let persons = persons_in(&stored);
        let person = |id: &MemberId| format!("{}{id}", schema::PERSON);
        let removed = persons.difference(&feed.person_ids);
        let added = feed.person_ids.difference(&persons);
        let version = feed.loaded_version.as_deref().map(ScalarValue::from);
        let version = (stored.get(schema::LOADED_VERSION) != version.as_ref())
            .then(|| (schema::LOADED_VERSION.to_owned(), version));
        let changes = single
            .chain(version)
            .chain(removed.map(|id| (person(id), None)))
            .chain(added.map(|id| (person(id), Some(true.into()))));
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }

    /// Forgets everything about the feed but that it was removed. That stays
    /// for good: another device may be changing it right now.
    pub fn mark_removed(mut area: AreaDocument, feed_id: FeedId, now: Timestamp) -> AreaDocument {
        let prefix = schema::feed_prefix(feed_id);
        EntryFields::remove(&mut area.document, &prefix);
        let mark = (schema::REMOVED_AT.to_owned(), Some(now.unix_millis.into()));
        EntryFields::write(&mut area.document, &prefix, [mark]);
        area
    }

    /// Without removed ones, ordered by identifier.
    pub fn list(area: &AreaDocument, visibility: Visibility) -> Vec<Feed> {
        list_ids(area)
            .filter_map(|feed_id| Self::find(area, feed_id, visibility))
            .collect()
    }

    /// Those that were removed in this area.
    pub fn list_removed(area: &AreaDocument) -> BTreeSet<FeedId> {
        list_ids(area)
            .filter(|feed_id| {
                let fields = EntryFields::read(&area.document, &schema::feed_prefix(*feed_id));
                fields.contains_key(schema::REMOVED_AT)
            })
            .collect()
    }

    /// Notes in the private area which version its events are from. The mark
    /// is new even if it is the same: then it replaces those of all devices.
    pub fn write_applied_version(
        mut private: AreaDocument,
        feed_id: FeedId,
        version: &str,
    ) -> AreaDocument {
        let mark = (schema::APPLIED_VERSION.to_owned(), Some(version.into()));
        let prefix = schema::feed_prefix(feed_id);
        EntryFields::write(&mut private.document, &prefix, [mark]);
        private
    }

    /// Those of all own devices that did not know of each other.
    pub fn list_applied_versions(private: &AreaDocument, feed_id: FeedId) -> BTreeSet<String> {
        let key = format!(
            "{}{}",
            schema::feed_prefix(feed_id),
            schema::APPLIED_VERSION
        );
        values(&private.document, &ROOT, &key)
            .filter_map(|(value, _)| value.into_string().ok())
            .collect()
    }

    /// The feeds of which the private area has or had events.
    pub fn list_applied(private: &AreaDocument) -> BTreeSet<FeedId> {
        list_ids(private).collect()
    }

    pub fn remove_applied_version(mut private: AreaDocument, feed_id: FeedId) -> AreaDocument {
        EntryFields::remove(&mut private.document, &schema::feed_prefix(feed_id));
        private
    }

    pub fn find(area: &AreaDocument, feed_id: FeedId, visibility: Visibility) -> Option<Feed> {
        let fields = EntryFields::read(&area.document, &schema::feed_prefix(feed_id));
        if fields.contains_key(schema::REMOVED_AT) {
            return None;
        }
        let text = |field| fields.get(field)?.as_str().map(ToOwned::to_owned);
        let flag = |field| fields.get(field).and_then(ScalarValue::as_bool);
        Some(Feed {
            feed_id,
            visibility,
            name: text(schema::NAME)?,
            url: text(schema::URL)?,
            person_ids: persons_in(&fields),
            is_reminding: flag(schema::IS_REMINDING).unwrap_or_default(),
            was_empty: flag(schema::WAS_EMPTY).unwrap_or_default(),
            loaded_version: text(schema::LOADED_VERSION),
        })
    }
}

fn list_ids(area: &AreaDocument) -> impl Iterator<Item = FeedId> {
    let ids = EntryFields::list_ids(&area.document, schema::FEED);
    ids.into_iter().filter_map(|id| FeedId::parse(&id))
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
    use automerge::AutoCommit;

    use super::*;
    use crate::{
        feed::test_data::{FEED_ID, feed},
        household::AreaId,
    };

    const NOW: Timestamp = Timestamp { unix_millis: 7 };
    const SHARED: Visibility = Visibility::Shared;

    fn area() -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        }
    }

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    #[test]
    fn a_feed_comes_back_after_every_change_and_the_same_writes_nothing() {
        let changed = Feed {
            name: "Holidays".into(),
            url: "https://example.org/other.ics".into(),
            person_ids: BTreeSet::from([MemberId::from_bytes([4; 16])]),
            is_reminding: true,
            was_empty: true,
            loaded_version: Some("v1".into()),
            ..feed()
        };
        let mut area = area();
        for feed in [feed(), changed, feed()] {
            area = FeedDocumentMapper::write(area, &feed);
            assert_eq!(
                FeedDocumentMapper::list(&area, SHARED),
                std::slice::from_ref(&feed)
            );
            assert_eq!(FeedDocumentMapper::find(&area, FEED_ID, SHARED), Some(feed));
        }
        let heads = area.document.get_heads();
        let mut area = FeedDocumentMapper::write(area, &feed());
        assert_eq!(area.document.get_heads(), heads);
        assert_eq!(
            FeedDocumentMapper::find(&area, FeedId::from_bytes([6; 16]), SHARED),
            None
        );
    }

    #[test]
    fn who_sees_a_feed_follows_from_its_area() {
        let area = FeedDocumentMapper::write(area(), &feed());
        let private = Feed {
            visibility: Visibility::Private,
            ..feed()
        };
        let list = FeedDocumentMapper::list;
        assert_eq!(list(&area, Visibility::Private), [private]);
        assert_eq!(FeedDocumentMapper::list_removed(&area), [].into());
        let area = FeedDocumentMapper::mark_removed(area, FEED_ID, NOW);
        assert_eq!(FeedDocumentMapper::list_removed(&area), [FEED_ID].into());
    }

    #[test]
    fn it_shows_if_two_devices_took_over_different_versions() {
        let applied = |area: &AreaDocument| {
            let versions = FeedDocumentMapper::list_applied_versions(area, FEED_ID);
            versions.into_iter().collect::<Vec<_>>()
        };
        let write = |area, version| {
            let mut area = FeedDocumentMapper::write_applied_version(area, FEED_ID, version);
            area.document.commit();
            area
        };
        let mut one = area();
        assert_eq!(applied(&one), Vec::<String>::new());
        one.document.commit();
        let mut other = write(fork(&mut one), "v1");
        one = write(one, "v2");
        assert_eq!(applied(&one), ["v2"]);
        one.document.merge(&mut other.document).unwrap();
        assert_eq!(applied(&one), ["v1", "v2"]);
        one = write(one, "v2");
        assert_eq!(applied(&one), ["v2"]);
        assert_eq!(FeedDocumentMapper::list_applied(&one), [FEED_ID].into());
        one = FeedDocumentMapper::remove_applied_version(one, FEED_ID);
        assert_eq!(FeedDocumentMapper::list_applied(&one), [].into());
    }

    #[test]
    fn a_removed_feed_stays_removed_while_another_device_changes_it() {
        let mut one = FeedDocumentMapper::write(area(), &feed());
        one.document.commit();
        let mut other = fork(&mut one);
        other = FeedDocumentMapper::write(
            other,
            &Feed {
                url: "https://example.org/new.ics".into(),
                ..feed()
            },
        );
        one = FeedDocumentMapper::mark_removed(one, FEED_ID, NOW);
        assert_eq!(FeedDocumentMapper::list(&one, SHARED), []);
        let fields = EntryFields::read(&one.document, &schema::feed_prefix(FEED_ID));
        assert_eq!(fields.into_keys().collect::<Vec<_>>(), [schema::REMOVED_AT]);

        one.document.merge(&mut other.document).unwrap();
        assert_eq!(FeedDocumentMapper::list(&one, SHARED), []);
        // Also after an app that still had the page open.
        let one = FeedDocumentMapper::write(one, &feed());
        assert_eq!(FeedDocumentMapper::list(&one, SHARED), []);
    }
}
