//! Data types of the inbox: plain data without behaviour.
//!
//! Private calendars are fetched while the private area is closed. What they
//! bring waits here, sealed so that only the open private area can read it.

use std::fmt;

use crate::{
    event::EventSource,
    feed::{Feed, ImportBatch, ImportedEvent},
    household::InboxEntryId,
};

/// What the server said about a file the last time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectState {
    /// With this version. Two of them can only be told apart: none is newer.
    Present(String),
    /// The server said that it does not exist any more.
    Gone,
}

/// What one file of a server brings. It is gone if `state` says so, not if it
/// has no events.
#[derive(Clone, PartialEq, Eq)]
pub struct InboxContent {
    pub source: EventSource,
    /// Where the file is on the server.
    pub href: String,
    pub state: ObjectState,
    pub events: Vec<ImportedEvent>,
    /// Only then something that is not there is gone.
    pub is_complete: bool,
}

/// Without what it is about, so that it never ends up in a log.
impl fmt::Debug for InboxContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InboxContent")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// A content as bytes, before it is sealed and after it was opened.
#[derive(Clone, PartialEq, Eq)]
pub struct InboxPlaintext {
    pub entry_id: InboxEntryId,
    pub source: EventSource,
    pub state: ObjectState,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for InboxPlaintext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InboxPlaintext")
            .field("entry_id", &self.entry_id)
            .finish_non_exhaustive()
    }
}

/// A content that only the open private area can read. The rest can be read
/// by all own devices, also while they are locked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedEntry {
    pub entry_id: InboxEntryId,
    pub source: EventSource,
    pub state: ObjectState,
    pub ephemeral_public_key: [u8; 32],
    pub nonce: [u8; 24],
    pub ciphertext: Vec<u8>,
}

/// What a document holds for one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingEntry {
    pub entry_id: InboxEntryId,
    /// Missing if it is damaged or written by a newer app.
    pub sealed: Option<SealedEntry>,
}

/// An entry with what was in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedEntry {
    pub content: InboxContent,
    /// Tells exactly which one was taken over.
    pub sealed: SealedEntry,
}

/// What was in the inbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenedInbox {
    /// Two of the same file if two devices fetched it at the same time.
    pub entries: Vec<OpenedEntry>,
    /// Also those only a newer app can read. Once each.
    pub damaged_entry_ids: Vec<InboxEntryId>,
}

/// A content that may be taken over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentEntry {
    pub feed: Feed,
    /// That of the batch.
    pub version: String,
    pub batch: ImportBatch,
    /// Several if own devices fetched the same at the same time.
    pub sealed: Vec<SealedEntry>,
}

/// What to do with the inbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InboxPlan {
    pub current: Vec<CurrentEntry>,
    /// To be fetched again. Until then their events stay as they are.
    pub outdated: Vec<Feed>,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::{
        event::test_data::*,
        feed::test_data::{FEED_ID, server_event},
        household::EventId,
    };

    pub(crate) const ENTRY_ID: InboxEntryId = InboxEntryId::from_bytes([0x1e; 16]);

    pub(crate) fn present(version: &str) -> ObjectState {
        ObjectState::Present(version.into())
    }

    pub(crate) fn inbox_content(state: ObjectState) -> InboxContent {
        let mut series = server_event("series").content;
        series.place = Some("Exampletown".into());
        series.recurrence = Some(every_tuesday(None));
        series.excluded_days = [DAY].into();
        InboxContent {
            source: EventSource::Feed(FEED_ID),
            href: "/calendars/made-up.ics".into(),
            state,
            events: vec![
                ImportedEvent {
                    event_id: EventId::from_bytes([1; 16]),
                    content: series,
                },
                ImportedEvent {
                    event_id: EventId::from_bytes([2; 16]),
                    content: server_event("once").content,
                },
            ],
            is_complete: true,
        }
    }

    pub(crate) fn sealed_entry(state: ObjectState) -> SealedEntry {
        SealedEntry {
            entry_id: ENTRY_ID,
            source: EventSource::Feed(FEED_ID),
            state,
            ephemeral_public_key: [3; 32],
            nonce: [4; 24],
            ciphertext: vec![5; 1040],
        }
    }
}
