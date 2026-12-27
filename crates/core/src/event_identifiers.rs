//! Identifiers of events that other calendars bring.

use jiff::civil::Date;
use sha2::{Digest, Sha256};

use crate::{
    event::{EventContent, EventTime},
    event_time_codec::EventTimeCodec,
    household::{EventId, FeedId},
};

const FEED_EVENT_CONTEXT: &[u8] = b"mentalibra/feed-event/1";

/// Works identifiers out instead of drawing them, so that every device gets
/// the same one for the same event.
#[derive(Debug)]
pub(crate) struct EventIdentifiers;

impl EventIdentifiers {
    /// The event a calendar calls `uid`, or the one that replaces a day of it.
    pub fn from_uid(feed_id: FeedId, uid: &str, replaced_day: Option<Date>) -> EventId {
        let day = replaced_day.map(|day| day.to_string()).unwrap_or_default();
        derive(feed_id, &["uid", uid, &day])
    }

    /// For an event without a name of its own. If its title or time changes,
    /// it is another one.
    pub fn from_content(feed_id: FeedId, content: &EventContent) -> EventId {
        let time: &EventTime = &content.time;
        let time = EventTimeCodec::encode(time, content.recurrence.as_ref());
        derive(feed_id, &["content", &content.title, &time])
    }
}

/// Each part goes in with its length, so that no two lists look the same.
fn derive(feed_id: FeedId, parts: &[&str]) -> EventId {
    let mut hash = Sha256::new();
    hash.update(FEED_EVENT_CONTEXT);
    hash.update(feed_id.to_bytes());
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    let hash: [u8; 32] = hash.finalize().into();
    let (start, _) = hash.split_first_chunk().expect("32 bytes hold 16");
    EventId::from_bytes(*start)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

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

    /// Another one would make every event of a feed twice.
    #[test]
    fn identifiers_stay_the_same_in_every_version_of_the_app() {
        let id = EventIdentifiers::from_uid(FEED_ID, "holiday@example.org", None);
        assert_eq!(id.to_string(), "31a6bf8436de5e969b1faad0426ae364");
    }
}
