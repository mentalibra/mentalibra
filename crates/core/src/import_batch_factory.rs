//! Creating a batch from what waited in the inbox.

use crate::{
    feed::{Feed, ImportBatch},
    inbox::InboxContent,
};

/// Turns a content back into what the feed brought.
#[derive(Debug)]
pub struct ImportBatchFactory;

impl ImportBatchFactory {
    /// Whom the events are about says the feed as it is now.
    pub fn create(feed: &Feed, content: InboxContent) -> ImportBatch {
        ImportBatch {
            feed_id: feed.feed_id,
            person_ids: feed.person_ids.clone(),
            events: content.events,
            is_complete: content.is_complete,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        feed::test_data::{FEED_ID, feed},
        inbox::test_data::{inbox_content, present},
    };

    #[test]
    fn a_batch_has_the_events_of_the_content_and_the_persons_of_the_feed() {
        for is_complete in [true, false] {
            let content = InboxContent {
                is_complete,
                ..inbox_content(present("v1"))
            };
            let batch = ImportBatchFactory::create(&feed(), content.clone());
            let expected = ImportBatch {
                feed_id: FEED_ID,
                person_ids: feed().person_ids,
                events: content.events,
                is_complete,
            };
            assert_eq!(batch, expected);
        }
    }
}
