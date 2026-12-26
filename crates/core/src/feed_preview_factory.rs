//! Creating the preview of a feed.

use jiff::civil::Date;

use crate::{
    event::EventTime,
    feed::{FeedContent, FeedPreview, ServerEvent},
};

/// Shows enough to tell whether it is the right link.
#[derive(Debug)]
pub struct FeedPreviewFactory;

impl FeedPreviewFactory {
    /// Counts what is in the file. The next event is the first one that ends
    /// today or later; a series counts with its first day.
    pub fn create(content: FeedContent, today: Date) -> FeedPreview {
        let events = content.events.iter().filter(|event| !event.is_cancelled);
        let next = events
            .clone()
            .filter(|event| find_days(event).1 >= today)
            .min_by_key(|event| find_days(event));
        FeedPreview {
            event_count: events.count(),
            next_title: next.map(|event| event.content.title.clone()),
            next_day: next.map(|event| find_days(event).0),
            suggested_name: content.name,
        }
    }
}

const fn find_days(event: &ServerEvent) -> (Date, Date) {
    let (EventTime::AllDay {
        first_day: start,
        last_day: end,
    }
    | EventTime::Timed { start, end, .. }) = &event.content.time;
    (*start, *end)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{event::test_data::*, feed::test_data::server_event};

    #[test]
    fn a_preview_counts_the_events_and_names_the_next_one() {
        let on = |title: &str, time| {
            let mut event = server_event(title);
            event.content.time = time;
            event
        };
        let mut cancelled = on("cancelled", whole_days(DAY, DAY));
        cancelled.is_cancelled = true;
        let content = FeedContent {
            name: Some("Holidays".into()),
            events: vec![
                on("later", afternoon(date(2027, 3, 1))),
                cancelled,
                on("over", whole_days(date(2027, 1, 1), date(2027, 1, 4))),
                on("now", whole_days(date(2027, 1, 2), DAY)),
            ],
            unreadable_count: 0,
        };
        assert_eq!(
            FeedPreviewFactory::create(content, DAY),
            FeedPreview {
                suggested_name: Some("Holidays".into()),
                event_count: 3,
                next_title: Some("now".into()),
                next_day: Some(date(2027, 1, 2)),
            }
        );
    }

    #[test]
    fn nothing_comes_next_if_everything_is_over() {
        let content = FeedContent {
            events: vec![server_event("a")],
            ..FeedContent::default()
        };
        let preview = FeedPreviewFactory::create(content, date(2027, 1, 6));
        assert_eq!((preview.event_count, preview.next_day), (1, None));
        assert_eq!(preview.next_title, None);
    }
}
