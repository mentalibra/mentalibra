//! Taking over what another calendar says.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    event::{BusyReason, Event, EventContent, EventSource},
    event_draft::{EventEntry, EventVisibility},
    feed::{ImportBatch, ImportedEvent},
    household::{EventId, Timestamp},
    visibility::Visibility,
};

/// What has to be written so that the household has the same.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportResult {
    pub changed: Vec<EventEntry>,
    pub removed: Vec<EventId>,
}

/// Compares the events of the household with those of a feed.
#[derive(Debug)]
pub struct EventImport;

impl EventImport {
    /// `stored` may hold any events; only those of the feed count. What the
    /// feed does not have any more is removed, unless parts of it could not
    /// be read. It does not go to the trash: it never was an event of ours.
    /// An event that would take the place of somebody else's is left out: no
    /// feed can bring one, only a changed app. `visibility` is that of the
    /// feed.
    pub fn run(
        stored: Vec<EventEntry>,
        batch: ImportBatch,
        visibility: Visibility,
        now: Timestamp,
    ) -> ImportResult {
        let ImportBatch {
            feed_id,
            person_ids,
            events,
            is_complete,
        } = batch;
        let source = EventSource::Feed(feed_id);
        let visibility = match visibility {
            Visibility::Shared => EventVisibility::Shared,
            Visibility::Private => EventVisibility::Private,
        };
        let (own, others): (Vec<_>, Vec<_>) = stored
            .into_iter()
            .partition(|entry| entry.event.source == source);
        let others = others.into_iter().map(|entry| entry.event.event_id);
        let others: BTreeSet<_> = others.collect();
        let mut stored: BTreeMap<_, _> = own
            .into_iter()
            .map(|entry| (entry.event.event_id, entry.event))
            .collect();
        let mut changed = Vec::new();
        let events = events.into_iter();
        for ImportedEvent { event_id, content } in
            events.filter(|event| !others.contains(&event.event_id))
        {
            let before = stored.remove(&event_id);
            let created_at = before.as_ref().map_or(now, |before| before.created_at);
            let event = create(event_id, source, content, &person_ids, created_at);
            if before.as_ref() != Some(&event) {
                changed.push(EventEntry { event, visibility });
            }
        }
        let removed = stored.into_keys().filter(|_| is_complete).collect();
        ImportResult { changed, removed }
    }
}

fn create(
    event_id: EventId,
    source: EventSource,
    content: EventContent,
    person_ids: &BTreeSet<crate::household::MemberId>,
    created_at: Timestamp,
) -> Event {
    Event {
        event_id,
        source,
        title: content.title,
        place: content.place,
        time: content.time,
        recurrence: content.recurrence,
        excluded_days: content.excluded_days,
        series: None,
        continues: None,
        person_ids: person_ids.clone(),
        busy_id: None,
        busy_reason: BusyReason::BusyOnly,
        created_at,
        trashed_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::test_data::*,
        feed::test_data::{FEED_ID, content, feed},
        household::FeedId,
    };

    const NOW: Timestamp = Timestamp { unix_millis: 50 };
    const LATER: Timestamp = Timestamp { unix_millis: 60 };

    fn id(number: u8) -> EventId {
        EventId::from_bytes([number; 16])
    }

    fn batch(events: &[(u8, &str)], is_complete: bool) -> ImportBatch {
        ImportBatch {
            feed_id: FEED_ID,
            person_ids: feed().person_ids,
            events: events
                .iter()
                .map(|(number, title)| ImportedEvent {
                    event_id: id(*number),
                    content: content(title, whole_days(DAY, DAY)),
                })
                .collect(),
            is_complete,
        }
    }

    fn titles(entries: &[EventEntry]) -> Vec<&str> {
        let entries = entries.iter();
        entries.map(|entry| entry.event.title.as_str()).collect()
    }

    #[test]
    fn new_changed_and_missing_events_are_told_apart() {
        let first = EventImport::run(
            Vec::new(),
            batch(&[(1, "a"), (2, "b"), (3, "c")], true),
            Visibility::Shared,
            NOW,
        );
        assert_eq!(titles(&first.changed), ["a", "b", "c"]);
        assert_eq!(first.removed, []);
        let event = &first.changed[0].event;
        assert_eq!(event.source, EventSource::Feed(FEED_ID));
        assert_eq!(event.person_ids, feed().person_ids);
        assert_eq!(event.created_at, NOW);
        assert_eq!(first.changed[0].visibility, EventVisibility::Shared);

        let private = batch(&[(1, "a")], true);
        let private = EventImport::run(Vec::new(), private, Visibility::Private, NOW);
        assert_eq!(private.changed[0].visibility, EventVisibility::Private);

        let stored = first.changed;
        let again = batch(&[(1, "a"), (2, "b"), (3, "c")], true);
        let same = EventImport::run(stored.clone(), again, Visibility::Shared, LATER);
        assert_eq!(same, ImportResult::default());

        let next = batch(&[(1, "a"), (2, "new"), (4, "d")], true);
        let next = EventImport::run(stored.clone(), next, Visibility::Shared, LATER);
        assert_eq!(titles(&next.changed), ["new", "d"]);
        assert_eq!(next.changed[0].event.created_at, NOW);
        assert_eq!(next.removed, [id(3)]);

        let partly = EventImport::run(stored, batch(&[(4, "d")], false), Visibility::Shared, LATER);
        assert_eq!(titles(&partly.changed), ["d"]);
        assert_eq!(partly.removed, []);
    }

    #[test]
    fn events_of_others_are_never_touched() {
        let from = |number, source| EventEntry {
            event: Event {
                event_id: id(number),
                source,
                ..plain_event()
            },
            visibility: EventVisibility::Shared,
        };
        let stored = vec![
            from(1, EventSource::Mentalibra),
            from(2, EventSource::Feed(FeedId::from_bytes([6; 16]))),
            from(3, EventSource::Unknown),
        ];
        let run = |batch| EventImport::run(stored.clone(), batch, Visibility::Shared, NOW);
        assert_eq!(run(batch(&[], true)), ImportResult::default());
        let forged = batch(&[(1, "a"), (2, "b"), (3, "c"), (4, "d")], true);
        assert_eq!(titles(&run(forged).changed), ["d"]);
    }

    #[test]
    fn whom_it_is_about_follows_the_feed() {
        let first = EventImport::run(
            Vec::new(),
            batch(&[(1, "a")], true),
            Visibility::Shared,
            NOW,
        );
        let for_nobody = ImportBatch {
            person_ids: BTreeSet::new(),
            ..batch(&[(1, "a")], true)
        };
        let next = EventImport::run(first.changed, for_nobody, Visibility::Shared, NOW);
        assert_eq!(next.changed[0].event.person_ids, BTreeSet::new());
    }
}
