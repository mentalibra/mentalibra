//! What stays behind when a feed is removed.

use std::collections::BTreeSet;

use crate::{
    event::{Event, EventSource},
    household::FeedId,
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
}
