//! Rules for feeds.

use crate::{
    event_rules::MAX_TEXT_CHARS,
    feed::{Feed, FeedDraft, FeedProblem, ImportBatch, ImportStep},
    inbox_codec::InboxCodec,
    inbox_content_factory::InboxContentFactory,
    inbox_rules::InboxRules,
    visibility::Visibility,
};

/// Every device loads all of them.
const MAX_FEEDS: usize = 50;

/// Everything is kept on every phone, and its history as well.
const MAX_EVENTS: usize = 2_000;

/// Decides what may be saved of a feed.
#[derive(Debug)]
pub struct FeedRules;

impl FeedRules {
    /// What is wrong with the draft, if anything is. `feeds` are those in the
    /// same area. Which addresses are allowed is decided elsewhere.
    pub fn check(draft: &FeedDraft, feeds: &[Feed]) -> Result<(), FeedProblem> {
        let name = draft.name.trim();
        if name.is_empty() {
            return Err(FeedProblem::NameMissing);
        }
        if name.chars().count() > MAX_TEXT_CHARS {
            return Err(FeedProblem::NameTooLong);
        }
        let mut others = feeds.iter();
        let is_there =
            others.any(|feed| feed.url == draft.url.trim() && Some(feed.feed_id) != draft.feed_id);
        if is_there {
            return Err(FeedProblem::AlreadyThere);
        }
        if draft.feed_id.is_none() && feeds.len() >= MAX_FEEDS {
            return Err(FeedProblem::TooMany);
        }
        Ok(())
    }

    /// A calendar that is suddenly empty counts as empty only if it is so
    /// twice in a row.
    pub fn check_batch(feed: &Feed, batch: &ImportBatch) -> ImportStep {
        if batch.events.len() > MAX_EVENTS || is_too_large_for_inbox(feed, batch) {
            ImportStep::TooLarge
        } else if batch.events.is_empty() && batch.is_complete && !feed.was_empty {
            ImportStep::WaitAndSee
        } else {
            ImportStep::Import
        }
    }
}

fn is_too_large_for_inbox(feed: &Feed, batch: &ImportBatch) -> bool {
    feed.visibility == Visibility::Private
        && InboxRules::is_too_large(&InboxCodec::encode_content(&InboxContentFactory::create(
            batch,
        )))
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;

    use super::*;
    use crate::{
        feed::test_data::{FEED_ID, feed, server_event},
        feed::{FeedContent, ImportedEvent},
        feed_batch_factory::FeedBatchFactory,
        household::{EventId, FeedId},
    };

    fn draft(feed_id: Option<FeedId>, name: &str, url: &str) -> FeedDraft {
        FeedDraft {
            feed_id,
            visibility: Visibility::Shared,
            name: name.into(),
            url: url.into(),
            person_ids: Default::default(),
            is_reminding: false,
        }
    }

    #[test]
    fn a_feed_has_a_name_of_a_sensible_length() {
        let check = |name: &str| FeedRules::check(&draft(None, name, "x"), &[]);
        assert_eq!(check(" \n"), Err(FeedProblem::NameMissing));
        assert_eq!(check(&"ä".repeat(201)), Err(FeedProblem::NameTooLong));
        assert_eq!(check(&format!(" {} ", "ä".repeat(200))), Ok(()));
    }

    #[test]
    fn nobody_subscribes_to_the_same_link_twice() {
        let url = format!(" {}", feed().url);
        let check = |feed_id| FeedRules::check(&draft(feed_id, "x", &url), &[feed()]);
        assert_eq!(check(None), Err(FeedProblem::AlreadyThere));
        assert_eq!(check(Some(FEED_ID)), Ok(()));
        let other = FeedId::from_bytes([6; 16]);
        assert_eq!(check(Some(other)), Err(FeedProblem::AlreadyThere));
        assert_eq!(FeedRules::check(&draft(None, "x", "y"), &[feed()]), Ok(()));
    }

    #[test]
    fn there_are_at_most_fifty_feeds() {
        let feeds = |count| vec![feed(); count];
        let check = |feed_id, count| FeedRules::check(&draft(feed_id, "x", "y"), &feeds(count));
        assert_eq!(check(None, 49), Ok(()));
        assert_eq!(check(None, 50), Err(FeedProblem::TooMany));
        assert_eq!(check(Some(FEED_ID), 50), Ok(()));
    }

    #[test]
    fn a_calendar_that_is_suddenly_empty_gets_a_second_chance() {
        let was = |was_empty| Feed {
            was_empty,
            ..feed()
        };
        let empty = |unreadable_count| {
            let content = FeedContent {
                unreadable_count,
                ..FeedContent::default()
            };
            FeedBatchFactory::create(&feed(), content, jiff::civil::date(2027, 1, 5))
        };
        let check = FeedRules::check_batch;
        assert_eq!(check(&was(false), &empty(0)), ImportStep::WaitAndSee);
        assert_eq!(check(&was(true), &empty(0)), ImportStep::Import);
        // Nothing is removed then anyway.
        assert_eq!(check(&was(false), &empty(1)), ImportStep::Import);
    }

    #[test]
    fn a_huge_calendar_is_refused() {
        let of = |count| ImportBatch {
            feed_id: FEED_ID,
            person_ids: Default::default(),
            events: vec![
                ImportedEvent {
                    event_id: EventId::from_bytes([1; 16]),
                    content: server_event("a").content,
                };
                count
            ],
            is_complete: true,
        };
        let check = |count| FeedRules::check_batch(&feed(), &of(count));
        assert_eq!(check(2_000), ImportStep::Import);
        assert_eq!(check(2_001), ImportStep::TooLarge);

        // Many long lists of days fill more than the inbox takes.
        let mut long = of(2_000);
        for event in &mut long.events {
            let days = jiff::civil::date(2027, 1, 1).series(1.day());
            event.content.excluded_days = days.take(100).collect();
        }
        let private = Feed {
            visibility: Visibility::Private,
            ..feed()
        };
        let check = FeedRules::check_batch;
        assert_eq!(check(&feed(), &long), ImportStep::Import);
        assert_eq!(check(&private, &long), ImportStep::TooLarge);
        assert_eq!(check(&private, &of(2_000)), ImportStep::Import);
    }
}
