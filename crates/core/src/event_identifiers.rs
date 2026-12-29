//! Identifiers of events that several devices create on their own.

use jiff::civil::Date;
use sha2::{Digest, Sha256};

use crate::{
    event::{EventContent, EventTime, SeriesLink},
    event_time_codec::EventTimeCodec,
    household::{BusyId, EventId, FeedId, MemberId},
};

const BIRTHDAY_CONTEXT: &[u8] = b"mentalibra/birthday/1";
const FEED_EVENT_CONTEXT: &[u8] = b"mentalibra/feed-event/1";
const SERIES_DAY_CONTEXT: &[u8] = b"mentalibra/series-day/1";
const SERIES_DAY_BLOCK_CONTEXT: &[u8] = b"mentalibra/series-day-block/1";
const SERIES_REST_CONTEXT: &[u8] = b"mentalibra/series-rest/1";
const SERIES_REST_BLOCK_CONTEXT: &[u8] = b"mentalibra/series-rest-block/1";

/// Works identifiers out instead of drawing them, so that every device gets
/// the same one for the same event.
#[derive(Debug)]
pub(crate) struct EventIdentifiers;

impl EventIdentifiers {
    /// The birthday of somebody the household knows.
    pub fn from_person(person_id: MemberId) -> EventId {
        EventId::from_bytes(derive(BIRTHDAY_CONTEXT, person_id.to_bytes(), &[]))
    }

    /// The event a calendar calls `uid`, or the one that replaces a day of it.
    pub fn from_uid(feed_id: FeedId, uid: &str, replaced_day: Option<Date>) -> EventId {
        let day = replaced_day.map(|day| day.to_string()).unwrap_or_default();
        let parts = ["uid", uid, &day];
        EventId::from_bytes(derive(FEED_EVENT_CONTEXT, feed_id.to_bytes(), &parts))
    }

    /// For an event without a name of its own. If its title or time changes,
    /// it is another one.
    pub fn from_content(feed_id: FeedId, content: &EventContent) -> EventId {
        let time: &EventTime = &content.time;
        let time = EventTimeCodec::encode(time, content.recurrence.as_ref());
        let parts = ["content", &content.title, &time];
        EventId::from_bytes(derive(FEED_EVENT_CONTEXT, feed_id.to_bytes(), &parts))
    }

    /// The event that takes the place of a day of a series.
    pub fn from_series(series: SeriesLink) -> EventId {
        EventId::from_bytes(derive_day(SERIES_DAY_CONTEXT, series))
    }

    /// The first block of that event. Whoever sees the block learns nothing
    /// about the series: they do not know its identifier.
    pub fn block_from_series(series: SeriesLink) -> BusyId {
        BusyId::from_bytes(derive_day(SERIES_DAY_BLOCK_CONTEXT, series))
    }

    /// The event that goes on for a series from a day on.
    pub fn from_rest(series: SeriesLink) -> EventId {
        EventId::from_bytes(derive_day(SERIES_REST_CONTEXT, series))
    }

    /// The first block of that event, as with a single day.
    pub fn block_from_rest(series: SeriesLink) -> BusyId {
        BusyId::from_bytes(derive_day(SERIES_REST_BLOCK_CONTEXT, series))
    }
}

fn derive_day(context: &[u8], SeriesLink { event_id, day }: SeriesLink) -> [u8; 16] {
    derive(context, event_id.to_bytes(), &[&day.to_string()])
}

/// Each part goes in with its length, so that no two lists look the same.
pub(crate) fn derive(context: &[u8], origin: [u8; 16], parts: &[&str]) -> [u8; 16] {
    let mut hash = Sha256::new();
    hash.update(context);
    hash.update(origin);
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    let hash: [u8; 32] = hash.finalize().into();
    let (start, _) = hash.split_first_chunk().expect("32 bytes hold 16");
    *start
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::date;

    use super::*;
    use crate::{
        event::test_data::*,
        feed::test_data::{FEED_ID, content},
    };

    #[test]
    fn whatever_differs_gets_another_identifier_and_the_same_never_does() {
        let other = FeedId::from_bytes([6; 16]);
        let uid = |feed_id, uid, day| EventIdentifiers::from_uid(feed_id, uid, day);
        let titled =
            |title| EventIdentifiers::from_content(FEED_ID, &content(title, whole_days(DAY, DAY)));
        let timed = content("a", afternoon(DAY));
        let all = [
            uid(FEED_ID, "a", None),
            uid(other, "a", None),
            uid(FEED_ID, "b", None),
            uid(FEED_ID, "a", Some(DAY)),
            uid(FEED_ID, "a2027-01-05", None),
            titled("a"),
            titled("b"),
            EventIdentifiers::from_content(FEED_ID, &timed),
        ];
        assert_eq!(BTreeSet::from(all).len(), all.len());
        assert_eq!(uid(FEED_ID, "a", Some(DAY)), all[3]);
        assert_eq!(titled("a"), all[5]);
    }

    #[test]
    fn every_day_of_a_series_has_an_event_and_a_block_of_its_own() {
        let on = |id, day| SeriesLink {
            event_id: EventId::from_bytes([id; 16]),
            day,
        };
        let next = date(2027, 1, 12);
        let events = [on(1, DAY), on(1, next), on(2, DAY)].map(EventIdentifiers::from_series);
        assert_eq!(BTreeSet::from(events).len(), 3);
        let blocks = [on(1, DAY), on(1, next), on(2, DAY)].map(EventIdentifiers::block_from_series);
        assert_eq!(BTreeSet::from(blocks).len(), 3);
        assert_ne!(events[0].to_bytes(), blocks[0].to_bytes());
        // Two devices with different versions change the same day.
        assert_eq!(events[0].to_string(), "4d39b5f2c41e10dcfa175710529fced3");
        assert_eq!(blocks[0].to_string(), "de6681fdf5dd6e15a3e11c1296ea8400");
    }

    /// Another one would make every event of a feed twice.
    #[test]
    fn identifiers_stay_the_same_in_every_version_of_the_app() {
        let id = EventIdentifiers::from_uid(FEED_ID, "holiday@example.org", None);
        assert_eq!(id.to_string(), "31a6bf8436de5e969b1faad0426ae364");
    }
}
