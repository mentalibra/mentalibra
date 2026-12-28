//! Changing single days of an event that comes back.

use std::collections::BTreeSet;

use jiff::civil::Date;

use crate::{
    event::{Event, SeriesLink},
    event_draft::{EventEntry, EventVisibility},
    event_identifiers::EventIdentifiers,
    household::{EventId, Timestamp},
    occurrence_times::OccurrenceTimes,
};

/// Brings what is decided about one day into a series. A day that is
/// different becomes an event of its own, and the series leaves it out.
#[derive(Debug)]
pub struct SeriesUpdate;

impl SeriesUpdate {
    /// Which event takes the place of the day. Every device gets the same, so
    /// there is only one even if two change the day at the same time.
    pub fn find_replacement(series: SeriesLink) -> EventId {
        EventIdentifiers::from_series(series)
    }

    /// The event that takes the place of the day, still the same as the
    /// series. `None` if the series does not take place on that day.
    pub fn copy_day(series: &EventEntry, day: Date, now: Timestamp) -> Option<EventEntry> {
        let EventEntry { event, visibility } = series;
        if event.excluded_days.contains(&day) {
            return None;
        }
        let link = SeriesLink {
            event_id: event.event_id,
            day,
        };
        let is_busy = *visibility == EventVisibility::BusyOnly;
        Some(EventEntry {
            event: Event {
                event_id: EventIdentifiers::from_series(link),
                time: OccurrenceTimes::find_on(event, day)?,
                recurrence: None,
                excluded_days: BTreeSet::new(),
                series: Some(link),
                busy_id: is_busy.then(|| EventIdentifiers::block_from_series(link)),
                created_at: now,
                ..event.clone()
            },
            visibility: *visibility,
        })
    }

    /// Without the day.
    pub fn exclude(mut series: EventEntry, day: Date) -> EventEntry {
        series.event.excluded_days.insert(day);
        series
    }

    /// With the day again.
    pub fn include(mut series: EventEntry, day: Date) -> EventEntry {
        series.event.excluded_days.remove(&day);
        series
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{event::test_data::*, household::BusyId};

    use EventVisibility::{BusyOnly, Private, Shared};

    const NOW: Timestamp = Timestamp { unix_millis: 99 };
    const NEXT: Date = date(2027, 1, 19);

    fn series(visibility: EventVisibility) -> EventEntry {
        let event = Event {
            series: None,
            ..full_event()
        };
        EventEntry { event, visibility }
    }

    #[test]
    fn a_copied_day_is_like_the_series_but_an_event_of_its_own() {
        for visibility in [Shared, BusyOnly, Private] {
            let series = series(visibility);
            let link = SeriesLink {
                event_id: series.event.event_id,
                day: NEXT,
            };
            let expected = EventEntry {
                event: Event {
                    event_id: SeriesUpdate::find_replacement(link),
                    time: afternoon(NEXT),
                    recurrence: None,
                    excluded_days: BTreeSet::new(),
                    series: Some(link),
                    busy_id: (visibility == BusyOnly)
                        .then(|| EventIdentifiers::block_from_series(link)),
                    created_at: NOW,
                    ..series.event.clone()
                },
                visibility,
            };
            assert_ne!(expected.event.busy_id, Some(BusyId::from_bytes([9; 16])));
            assert_ne!(expected.event.event_id, series.event.event_id);
            assert_eq!(SeriesUpdate::copy_day(&series, NEXT, NOW), Some(expected));
        }
    }

    #[test]
    fn a_day_the_series_does_not_have_is_not_copied() {
        let excluded = date(2027, 1, 12);
        let after_the_end = date(2027, 7, 6);
        for day in [excluded, date(2027, 1, 6), after_the_end] {
            assert_eq!(SeriesUpdate::copy_day(&series(Shared), day, NOW), None);
        }
        let single = EventEntry {
            event: plain_event(),
            visibility: Shared,
        };
        assert_eq!(SeriesUpdate::copy_day(&single, DAY, NOW), None);
    }

    #[test]
    fn a_day_that_comes_back_leaves_the_series_as_it_was() {
        let series = series(Private);
        let without = SeriesUpdate::exclude(series.clone(), NEXT);
        assert!(without.event.excluded_days.contains(&NEXT));
        assert_eq!(without.event.excluded_days.len(), 2);
        assert_eq!(SeriesUpdate::include(without, NEXT), series);
    }
}
