//! What stays behind when a feed is removed.

use std::collections::BTreeSet;

use crate::{
    event::{Event, EventSource},
    household::FeedId,
    inbox::WaitingEntry,
    inbox_identifiers::InboxIdentifiers,
    job::{Job, JobKind},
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

    /// Whether what waits in the inbox was fetched for a feed that is not
    /// there any more. Its place tells whose it is, whatever it says about
    /// itself. In a place that belongs to no known feed, what cannot be read
    /// goes only once a feed was removed from there for sure.
    pub fn is_waiting_for_nobody(
        entry: &WaitingEntry,
        feed_ids: &BTreeSet<FeedId>,
        removed_ids: &BTreeSet<FeedId>,
    ) -> bool {
        let is_place_of_any = |feed_ids: &BTreeSet<FeedId>| {
            let mut feed_ids = feed_ids.iter();
            feed_ids.any(|id| InboxIdentifiers::from_feed(*id) == entry.entry_id)
        };
        let sealed = entry.sealed.as_ref();
        let is_of_feed = sealed.is_some_and(|sealed| matches!(sealed.source, EventSource::Feed(_)));
        !is_place_of_any(feed_ids) && (is_of_feed || is_place_of_any(removed_ids))
    }

    /// Whether the job loads a feed that is not in the same area.
    pub fn is_job_without_feed(job: &Job, feed_ids: &BTreeSet<FeedId>) -> bool {
        matches!(job.kind, JobKind::Feed(feed_id) if !feed_ids.contains(&feed_id))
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
    use crate::{
        event::test_data::plain_event,
        feed::test_data::FEED_ID,
        inbox::{ObjectState, SealedEntry, test_data::sealed_entry},
        job::test_data::new_job,
    };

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
    fn whatever_waits_for_a_feed_that_is_gone_waits_for_nobody() {
        let known = BTreeSet::from([FEED_ID]);
        let gone = FeedId::from_bytes([6; 16]);
        let entry = |place: FeedId, source: Option<EventSource>| WaitingEntry {
            entry_id: InboxIdentifiers::from_feed(place),
            sealed: source.map(|source| SealedEntry {
                source,
                ..sealed_entry(ObjectState::Gone)
            }),
        };
        let is_for_nobody = |entry: &WaitingEntry, removed: &[FeedId]| {
            let removed = removed.iter().copied().collect();
            LeftoverRules::is_waiting_for_nobody(entry, &known, &removed)
        };
        assert!(!is_for_nobody(
            &entry(FEED_ID, Some(EventSource::Feed(FEED_ID))),
            &[gone]
        ));
        assert!(is_for_nobody(
            &entry(gone, Some(EventSource::Feed(gone))),
            &[]
        ));
        // Damaged on purpose: it says that it is of the other feed.
        let of_gone = entry(FEED_ID, Some(EventSource::Feed(gone)));
        assert!(!is_for_nobody(&of_gone, &[gone]));
        let of_known = entry(gone, Some(EventSource::Feed(FEED_ID)));
        assert!(is_for_nobody(&of_known, &[gone]));
        for source in [None, Some(EventSource::Unknown)] {
            let entry = entry(gone, source);
            assert!(!is_for_nobody(&entry, &[]));
            assert!(!is_for_nobody(&entry, &[FEED_ID]));
            assert!(is_for_nobody(&entry, &[FEED_ID, gone]));
        }
    }

    #[test]
    fn a_job_needs_its_feed() {
        let known = BTreeSet::from([FEED_ID]);
        let of = |kind| Job { kind, ..new_job() };
        let is_without = |kind| LeftoverRules::is_job_without_feed(&of(kind), &known);
        assert!(!is_without(JobKind::Feed(FEED_ID)));
        assert!(!is_without(JobKind::Unknown));
        assert!(is_without(JobKind::Feed(FeedId::from_bytes([6; 16]))));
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
