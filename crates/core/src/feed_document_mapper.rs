//! Translates between feeds and the document of the area they are kept in.

use std::collections::BTreeSet;

use automerge::ScalarValue;

use crate::{
    area_schema as schema,
    entry_fields::{EntryFields, Fields},
    feed::Feed,
    household::{AreaDocument, FeedId, MemberId, Timestamp},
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
        let changes = single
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
    pub fn list(area: &AreaDocument) -> Vec<Feed> {
        EntryFields::list_ids(&area.document, schema::FEED)
            .iter()
            .filter_map(|id| Self::find(area, FeedId::parse(id)?))
            .collect()
    }

    pub fn find(area: &AreaDocument, feed_id: FeedId) -> Option<Feed> {
        let fields = EntryFields::read(&area.document, &schema::feed_prefix(feed_id));
        if fields.contains_key(schema::REMOVED_AT) {
            return None;
        }
        let text = |field| fields.get(field)?.as_str().map(ToOwned::to_owned);
        let flag = |field| fields.get(field).and_then(ScalarValue::as_bool);
        Some(Feed {
            feed_id,
            name: text(schema::NAME)?,
            url: text(schema::URL)?,
            person_ids: persons_in(&fields),
            is_reminding: flag(schema::IS_REMINDING).unwrap_or_default(),
            was_empty: flag(schema::WAS_EMPTY).unwrap_or_default(),
        })
    }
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
            ..feed()
        };
        let mut area = area();
        for feed in [feed(), changed, feed()] {
            area = FeedDocumentMapper::write(area, &feed);
            assert_eq!(FeedDocumentMapper::list(&area), std::slice::from_ref(&feed));
            assert_eq!(FeedDocumentMapper::find(&area, FEED_ID), Some(feed));
        }
        let heads = area.document.get_heads();
        let mut area = FeedDocumentMapper::write(area, &feed());
        assert_eq!(area.document.get_heads(), heads);
        assert_eq!(
            FeedDocumentMapper::find(&area, FeedId::from_bytes([6; 16])),
            None
        );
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
        assert_eq!(FeedDocumentMapper::list(&one), []);
        let fields = EntryFields::read(&one.document, &schema::feed_prefix(FEED_ID));
        assert_eq!(fields.into_keys().collect::<Vec<_>>(), [schema::REMOVED_AT]);

        one.document.merge(&mut other.document).unwrap();
        assert_eq!(FeedDocumentMapper::list(&one), []);
        // Also after an app that still had the page open.
        let one = FeedDocumentMapper::write(one, &feed());
        assert_eq!(FeedDocumentMapper::list(&one), []);
    }
}
