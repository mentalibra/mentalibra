//! What stays behind when a feed is removed.

use std::collections::BTreeSet;

use crate::{
    event::{Event, EventSource},
    household::FeedId,
    visibility::Visibility,
};

/// Decides what nobody needs any more.
#[derive(Debug)]
pub struct LeftoverRules;

impl LeftoverRules {
    /// Whether the event came from a feed that is not there any more. Both
    /// are in the same area, and an event never arrives before its feed.
    pub fn is_left_over(event: &Event, feed_ids: &BTreeSet<FeedId>) -> bool {
        match event.source {
            EventSource::Feed(feed_id) => !feed_ids.contains(&feed_id),
            EventSource::Mentalibra | EventSource::Unknown => false,
        }
    }

    /// The same for an event of a private feed. That one is in another area,
    /// which may arrive later. So only `removed_ids` tell for sure.
    pub fn is_of_removed_feed(event: &Event, removed_ids: &BTreeSet<FeedId>) -> bool {
        matches!(event.source, EventSource::Feed(feed_id) if removed_ids.contains(&feed_id))
    }

    /// Whether the event is in a backup without the feed it came from. Nobody
    /// could change or delete it after a restore.
    pub const fn is_without_feed_in_backup(event: &Event, visibility: Visibility) -> bool {
        matches!(
            (event.source, visibility),
            (EventSource::Feed(_), Visibility::Private)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{event::test_data::plain_event, feed::test_data::FEED_ID};

    #[test]
    fn only_events_of_a_feed_that_is_gone_are_left_over() {
        let known = BTreeSet::from([FEED_ID]);
        for (source, expected) in [
            (EventSource::Mentalibra, false),
            (EventSource::Unknown, false),
            (EventSource::Feed(FEED_ID), false),
            (EventSource::Feed(FeedId::from_bytes([6; 16])), true),
        ] {
            let event = Event {
                source,
                ..plain_event()
            };
            assert_eq!(LeftoverRules::is_left_over(&event, &known), expected);
        }
    }

    #[test]
    fn private_events_go_only_if_their_feed_was_removed_for_sure() {
        let removed = BTreeSet::from([FEED_ID]);
        for (source, is_removed, is_fetched) in [
            (EventSource::Mentalibra, false, false),
            (EventSource::Unknown, false, false),
            (EventSource::Feed(FEED_ID), true, true),
            (EventSource::Feed(FeedId::from_bytes([6; 16])), false, true),
        ] {
            let event = Event {
                source,
                ..plain_event()
            };
            assert_eq!(
                LeftoverRules::is_of_removed_feed(&event, &removed),
                is_removed
            );
            let is_without = LeftoverRules::is_without_feed_in_backup;
            assert_eq!(is_without(&event, Visibility::Private), is_fetched);
            assert!(!is_without(&event, Visibility::Shared));
        }
    }
}
