//! Creating what the household keeps of a feed.

use std::collections::{BTreeMap, BTreeSet};

use jiff::{ToSpan, civil::Date};

use crate::{
    event::{EventContent, EventTime},
    event_identifiers::EventIdentifiers,
    event_rules::MAX_TEXT_CHARS,
    feed::{Feed, FeedContent, ImportBatch, ImportedEvent, ServerEvent},
};

/// Whatever ended before the month that long ago is left out. By months, so
/// that a calendar in which nothing changes does not change every day.
const MONTHS_BACK: i32 = 12;

/// Brings the events of a file into the form of the household.
#[derive(Debug)]
pub struct FeedBatchFactory;

impl FeedBatchFactory {
    /// An event that replaces a day of a series becomes one of its own, and
    /// the series leaves that day out. If the file has two of the same name,
    /// the last one counts.
    pub fn create(feed: &Feed, content: FeedContent, today: Date) -> ImportBatch {
        let first_day = today.first_of_month().saturating_sub(MONTHS_BACK.months());
        let mut replaced: BTreeMap<String, BTreeSet<Date>> = BTreeMap::new();
        for event in &content.events {
            if let (Some(uid), Some(day)) = (&event.uid, event.replaced_day) {
                replaced.entry(uid.clone()).or_default().insert(day);
            }
        }
        let events: BTreeMap<_, _> = content
            .events
            .into_iter()
            .map(|event| {
                let event_id = match &event.uid {
                    Some(uid) => EventIdentifiers::from_uid(feed.feed_id, uid, event.replaced_day),
                    None => EventIdentifiers::from_content(feed.feed_id, &event.content),
                };
                (event_id, leave_out_replaced(event, &replaced))
            })
            .collect();
        ImportBatch {
            feed_id: feed.feed_id,
            person_ids: feed.person_ids.clone(),
            events: events
                .into_iter()
                .filter(|(_, event)| !event.is_cancelled && !is_over(&event.content, first_day))
                .map(|(event_id, event)| ImportedEvent {
                    event_id,
                    content: shorten(event.content),
                })
                .collect(),
            is_complete: content.unreadable_count == 0,
        }
    }
}

fn leave_out_replaced(
    mut event: ServerEvent,
    replaced: &BTreeMap<String, BTreeSet<Date>>,
) -> ServerEvent {
    let is_series = event.replaced_day.is_none() && event.content.recurrence.is_some();
    let days = event.uid.as_ref().and_then(|uid| replaced.get(uid));
    if let Some(days) = days.filter(|_| is_series) {
        event.content.excluded_days.extend(days);
    }
    event
}

/// A series is over with its last day, if it has one.
fn is_over(content: &EventContent, first_day: Date) -> bool {
    let (EventTime::AllDay { last_day: end, .. } | EventTime::Timed { end, .. }) = &content.time;
    let last = match &content.recurrence {
        Some(recurrence) => recurrence.last_date.map(|last_date| last_date.max(*end)),
        None => Some(*end),
    };
    last.is_some_and(|last| last < first_day)
}

fn shorten(content: EventContent) -> EventContent {
    let cut = |text: String| text.chars().take(MAX_TEXT_CHARS).collect();
    EventContent {
        title: cut(content.title),
        place: content.place.map(cut),
        ..content
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        event::test_data::*,
        feed::test_data::{FEED_ID, content, feed, server_event},
    };

    fn create(events: Vec<ServerEvent>) -> Vec<EventContent> {
        let content = FeedContent {
            events,
            ..FeedContent::default()
        };
        let batch = FeedBatchFactory::create(&feed(), content, DAY);
        batch
            .events
            .into_iter()
            .map(|event| event.content)
            .collect()
    }

    fn series(last_date: Option<Date>) -> ServerEvent {
        let mut series = server_event("series");
        series.content.recurrence = Some(every_tuesday(last_date));
        series
    }

    #[test]
    fn a_batch_belongs_to_its_feed_and_knows_whether_it_is_complete() {
        for (unreadable_count, is_complete) in [(0, true), (1, false)] {
            let file = FeedContent {
                name: None,
                events: vec![server_event("a")],
                unreadable_count,
            };
            assert_eq!(
                FeedBatchFactory::create(&feed(), file, DAY),
                ImportBatch {
                    feed_id: FEED_ID,
                    person_ids: feed().person_ids,
                    events: vec![ImportedEvent {
                        event_id: EventIdentifiers::from_uid(FEED_ID, "a", None),
                        content: content("a", whole_days(DAY, DAY)),
                    }],
                    is_complete,
                }
            );
        }
    }

    #[test]
    fn a_replaced_day_becomes_an_event_of_its_own() {
        let day = date(2027, 1, 12);
        let mut moved = server_event("series");
        moved.replaced_day = Some(day);
        moved.content.title = "moved".into();
        let mut cancelled = server_event("series");
        cancelled.replaced_day = Some(date(2027, 1, 19));
        cancelled.is_cancelled = true;
        let mut series = series(None);
        series.content.excluded_days = BTreeSet::from([date(2027, 1, 26)]);
        let mut other = server_event("other");
        other.content.recurrence = Some(every_tuesday(None));

        let created = create(vec![moved, other, series, cancelled]);
        assert_eq!(created.len(), 3);
        let find = |title: &str| {
            let mut created = created.iter();
            created.find(|event| event.title == title).unwrap()
        };
        assert_eq!(
            find("series").excluded_days,
            BTreeSet::from([day, date(2027, 1, 19), date(2027, 1, 26)])
        );
        assert_eq!(find("other").excluded_days, BTreeSet::new());
        assert_eq!(find("moved").excluded_days, BTreeSet::new());
    }

    /// Something that does not come back has no day to leave out.
    #[test]
    fn a_single_event_keeps_its_day() {
        let mut replaced = server_event("a");
        replaced.replaced_day = Some(DAY);
        let created = create(vec![server_event("a"), replaced]);
        assert_eq!(created.len(), 2);
        assert!(created.iter().all(|event| event.excluded_days.is_empty()));
    }

    #[test]
    fn events_without_a_name_are_told_apart_and_the_last_of_the_same_name_counts() {
        let nameless = |title: &str| ServerEvent {
            uid: None,
            content: content(title, whole_days(DAY, DAY)),
            ..server_event("")
        };
        let later = ServerEvent {
            content: content("later", whole_days(DAY, DAY)),
            ..server_event("a")
        };
        let mut titles: Vec<_> = create(vec![
            nameless("x"),
            server_event("a"),
            nameless("y"),
            nameless("x"),
            later,
        ])
        .into_iter()
        .map(|event| event.title)
        .collect();
        titles.sort();
        assert_eq!(titles, ["later", "x", "y"]);
    }

    #[test]
    fn what_ended_before_this_month_a_year_ago_or_was_cancelled_is_left_out() {
        let ends = |last_day| {
            let mut event = server_event("a");
            event.content.time = whole_days(date(2025, 1, 1), last_day);
            create(vec![event]).len()
        };
        assert_eq!(ends(date(2025, 12, 31)), 0);
        assert_eq!(ends(date(2026, 1, 1)), 1);
        let mut timed = server_event("a");
        timed.content.time = afternoon(date(2025, 12, 31));
        assert_eq!(create(vec![timed]).len(), 0);

        let since_2020 = |last_date| {
            let mut series = series(last_date);
            series.content.time = whole_days(date(2020, 1, 7), date(2020, 1, 7));
            create(vec![series]).len()
        };
        assert_eq!(since_2020(None), 1);
        assert_eq!(since_2020(Some(date(2026, 1, 1))), 1);
        assert_eq!(since_2020(Some(date(2025, 12, 31))), 0);

        let mut cancelled = server_event("a");
        cancelled.is_cancelled = true;
        assert_eq!(create(vec![cancelled]).len(), 0);
    }

    #[test]
    fn long_texts_are_cut() {
        let mut event = server_event("a");
        event.content.title = "ä".repeat(201);
        event.content.place = Some("b".repeat(300));
        let created = create(vec![event]).remove(0);
        assert_eq!(created.title, "ä".repeat(200));
        assert_eq!(created.place.unwrap(), "b".repeat(200));
    }
}
