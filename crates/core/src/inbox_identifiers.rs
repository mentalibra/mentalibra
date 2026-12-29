//! Identifiers of what waits in the inbox.

use crate::{
    event::EventSource,
    event_identifiers::derive,
    household::{FeedId, InboxEntryId},
};

/// A feed is one file. Where it is stays secret, and may change.
pub(crate) const FEED_HREF: &str = "";

const INBOX_ENTRY_CONTEXT: &[u8] = b"mentalibra/inbox-entry/1";

/// Works identifiers out instead of drawing them, so that a file has only one
/// place in the inbox, whichever device fetched it.
#[derive(Debug)]
pub(crate) struct InboxIdentifiers;

impl InboxIdentifiers {
    pub fn from_feed(feed_id: FeedId) -> InboxEntryId {
        Self::from_file(EventSource::Feed(feed_id), FEED_HREF)
    }

    pub fn from_file(source: EventSource, href: &str) -> InboxEntryId {
        let (kind, origin) = match source {
            EventSource::Feed(feed_id) => ("feed", feed_id.to_bytes()),
            // Never comes from a server.
            EventSource::Mentalibra | EventSource::Unknown => ("unknown", [0; 16]),
        };
        InboxEntryId::from_bytes(derive(INBOX_ENTRY_CONTEXT, origin, &[kind, href]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::household::FeedId;

    #[test]
    fn a_file_always_gets_the_same_identifier_and_no_other_file_does() {
        let feed = |id| EventSource::Feed(FeedId::from_bytes([id; 16]));
        let id = InboxIdentifiers::from_file(feed(1), "/a.ics");
        // Other devices have it stored.
        assert_eq!(id.to_string(), "8bbf66dc73de8446b25822407944e9f9");
        assert_ne!(id, InboxIdentifiers::from_file(feed(1), "/b.ics"));
        assert_ne!(id, InboxIdentifiers::from_file(feed(2), "/a.ics"));
        assert_ne!(
            InboxIdentifiers::from_file(feed(0), "/a.ics"),
            InboxIdentifiers::from_file(EventSource::Unknown, "/a.ics")
        );
    }
}
