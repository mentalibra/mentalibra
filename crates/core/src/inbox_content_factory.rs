//! Creating what goes into the inbox.

use sha2::{Digest, Sha256};

use crate::{
    event::EventSource,
    feed::ImportBatch,
    inbox::{InboxContent, ObjectState},
    inbox_codec::InboxCodec,
    inbox_identifiers::FEED_HREF,
};

/// Creates the content of a private feed.
#[derive(Debug)]
pub struct InboxContentFactory;

impl InboxContentFactory {
    /// The version is worked out from what the household keeps of the feed,
    /// not from the file: many servers write the current time into it.
    pub fn create(batch: &ImportBatch) -> InboxContent {
        let content = InboxContent {
            source: EventSource::Feed(batch.feed_id),
            href: FEED_HREF.into(),
            state: ObjectState::Present(String::new()),
            events: batch.events.clone(),
            is_complete: batch.is_complete,
        };
        let version = Sha256::digest(InboxCodec::encode_content(&content).bytes);
        let version = version.iter().map(|byte| format!("{byte:02x}")).collect();
        InboxContent {
            state: ObjectState::Present(version),
            ..content
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::test_data::*,
        feed::{ImportedEvent, test_data::*},
        household::{EventId, MemberId},
    };

    fn batch() -> ImportBatch {
        ImportBatch {
            feed_id: FEED_ID,
            person_ids: feed().person_ids,
            events: vec![ImportedEvent {
                event_id: EventId::from_bytes([1; 16]),
                content: content("a", whole_days(DAY, DAY)),
            }],
            is_complete: true,
        }
    }

    #[test]
    fn the_version_changes_only_with_the_events() {
        let first = InboxContentFactory::create(&batch());
        assert_eq!(first.source, EventSource::Feed(FEED_ID));
        assert_eq!(first.events, batch().events);
        assert!(first.is_complete);
        assert!(matches!(&first.state, ObjectState::Present(version) if version.len() == 64));

        let about_nobody = ImportBatch {
            person_ids: [MemberId::from_bytes([9; 16])].into(),
            ..batch()
        };
        assert_eq!(InboxContentFactory::create(&about_nobody), first);
        let mut renamed = batch();
        renamed.events[0].content.title = "b".into();
        let incomplete = ImportBatch {
            is_complete: false,
            ..batch()
        };
        for other in [renamed, incomplete] {
            let other = InboxContentFactory::create(&other);
            assert_ne!(other.state, first.state);
        }
    }
}
