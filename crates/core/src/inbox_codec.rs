//! Turns what is in the inbox into bytes and back.

use std::collections::BTreeSet;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{
    event::{EventContent, EventSource},
    event_time_codec::EventTimeCodec,
    feed::ImportedEvent,
    household::{EventId, FeedId, InboxEntryId},
    inbox::{InboxContent, InboxPlaintext, ObjectState, SealedEntry},
    inbox_identifiers::InboxIdentifiers,
};

/// Encodes contents before they are sealed, and entries afterwards. Bytes
/// that do not follow the format are refused as a whole.
#[derive(Debug)]
pub struct InboxCodec;

/// The size of a content tells only how many of these it fills.
const BLOCK_BYTES: usize = 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredContent {
    source: StoredSource,
    href: String,
    state: StoredState,
    events: Vec<StoredEvent>,
    is_complete: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredEvent {
    event_id: String,
    title: String,
    place: Option<String>,
    /// As in [`EventTimeCodec`].
    time: String,
    excluded_days: BTreeSet<Date>,
}

#[derive(Serialize, Deserialize)]
struct StoredEntry {
    source: StoredSource,
    state: StoredState,
    ephemeral_public_key: [u8; 32],
    nonce: [u8; 24],
    ciphertext: Vec<u8>,
}

/// Only ever add at the end: the position is what is stored.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
enum StoredSource {
    Unknown,
    Feed(FeedId),
}

/// Only ever add at the end: the position is what is stored.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
enum StoredState {
    Present(String),
    Gone,
}

impl InboxCodec {
    /// Fills up to whole kilobytes.
    pub fn encode_content(content: &InboxContent) -> InboxPlaintext {
        let mut bytes = serde_json::to_vec(&StoredContent {
            source: encode_source(content.source),
            href: content.href.clone(),
            state: encode_state(&content.state),
            events: content.events.iter().map(encode_event).collect(),
            is_complete: content.is_complete,
        })
        .expect("plain data can always be written");
        // JSON may end with any number of spaces.
        bytes.resize(bytes.len().next_multiple_of(BLOCK_BYTES), b' ');
        InboxPlaintext {
            entry_id: InboxIdentifiers::from_file(content.source, &content.href),
            source: content.source,
            state: content.state.clone(),
            bytes,
        }
    }

    /// `None` if it is unreadable, or if the entry around it said something
    /// else about which file and version it is.
    pub fn decode_content(plaintext: &InboxPlaintext) -> Option<InboxContent> {
        let stored: StoredContent = serde_json::from_slice(&plaintext.bytes).ok()?;
        let entry_id = InboxIdentifiers::from_file(plaintext.source, &stored.href);
        let is_same = entry_id == plaintext.entry_id
            && stored.source == encode_source(plaintext.source)
            && stored.state == encode_state(&plaintext.state);
        let events = stored.events.into_iter().map(decode_event);
        is_same.then_some(InboxContent {
            source: plaintext.source,
            href: stored.href,
            state: plaintext.state.clone(),
            events: events.collect::<Option<_>>()?,
            is_complete: stored.is_complete,
        })
    }

    /// Without the identifier: that is where the bytes are kept.
    pub fn encode_entry(entry: &SealedEntry) -> Vec<u8> {
        encode_stored_entry(&StoredEntry {
            source: encode_source(entry.source),
            state: encode_state(&entry.state),
            ephemeral_public_key: entry.ephemeral_public_key,
            nonce: entry.nonce,
            ciphertext: entry.ciphertext.clone(),
        })
    }

    /// `None` also for what only a newer app knows.
    pub fn decode_entry(entry_id: InboxEntryId, bytes: &[u8]) -> Option<SealedEntry> {
        let stored: StoredEntry = postcard::from_bytes(bytes).ok()?;
        if encode_stored_entry(&stored) != bytes {
            return None;
        }
        Some(SealedEntry {
            entry_id,
            source: match stored.source {
                StoredSource::Unknown => EventSource::Unknown,
                StoredSource::Feed(feed_id) => EventSource::Feed(feed_id),
            },
            state: match stored.state {
                StoredState::Present(version) => ObjectState::Present(version),
                StoredState::Gone => ObjectState::Gone,
            },
            ephemeral_public_key: stored.ephemeral_public_key,
            nonce: stored.nonce,
            ciphertext: stored.ciphertext,
        })
    }
}

fn encode_stored_entry(entry: &StoredEntry) -> Vec<u8> {
    postcard::to_stdvec(entry).expect("plain data can always be written")
}

/// Events of Mentalibra never come from a server.
const fn encode_source(source: EventSource) -> StoredSource {
    match source {
        EventSource::Feed(feed_id) => StoredSource::Feed(feed_id),
        EventSource::Mentalibra | EventSource::Unknown => StoredSource::Unknown,
    }
}

fn encode_state(state: &ObjectState) -> StoredState {
    match state {
        ObjectState::Present(version) => StoredState::Present(version.clone()),
        ObjectState::Gone => StoredState::Gone,
    }
}

fn encode_event(event: &ImportedEvent) -> StoredEvent {
    let content = &event.content;
    StoredEvent {
        event_id: event.event_id.to_string(),
        title: content.title.clone(),
        place: content.place.clone(),
        time: EventTimeCodec::encode(&content.time, content.recurrence.as_ref()),
        excluded_days: content.excluded_days.clone(),
    }
}

fn decode_event(stored: StoredEvent) -> Option<ImportedEvent> {
    let (time, recurrence) = EventTimeCodec::decode(&stored.time)?;
    Some(ImportedEvent {
        event_id: EventId::parse(&stored.event_id)?,
        content: EventContent {
            title: stored.title,
            place: stored.place,
            time,
            recurrence,
            excluded_days: stored.excluded_days,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::test_data::*;

    fn states() -> [ObjectState; 2] {
        [present("v1"), ObjectState::Gone]
    }

    #[test]
    fn a_content_is_the_same_afterwards() {
        for state in states() {
            let content = inbox_content(state);
            let plaintext = InboxCodec::encode_content(&content);
            assert_eq!(InboxCodec::decode_content(&plaintext), Some(content));
        }
    }

    #[test]
    fn the_size_tells_only_the_number_of_kilobytes() {
        let size = |title: usize| {
            let mut content = inbox_content(present("v1"));
            content.events.truncate(1);
            content.events[0].content.title = "x".repeat(title);
            let plaintext = InboxCodec::encode_content(&content);
            assert_eq!(InboxCodec::decode_content(&plaintext), Some(content));
            plaintext.bytes.len()
        };
        assert_eq!(size(1), 1024);
        assert_eq!(size(200), 1024);
        assert_eq!(size(1024), 2048);
    }

    #[test]
    fn a_content_under_another_label_is_refused() {
        let plaintext = InboxCodec::encode_content(&inbox_content(present("v1")));
        for state in [present("v2"), ObjectState::Gone] {
            let relabelled = InboxPlaintext {
                state,
                ..plaintext.clone()
            };
            assert_eq!(InboxCodec::decode_content(&relabelled), None);
        }
        // Even in the place where it would belong then.
        let source = EventSource::Feed(FeedId::from_bytes([9; 16]));
        for entry_id in [
            plaintext.entry_id,
            InboxIdentifiers::from_file(source, "/calendars/made-up.ics"),
        ] {
            let relabelled = InboxPlaintext {
                source,
                entry_id,
                ..plaintext.clone()
            };
            assert_eq!(InboxCodec::decode_content(&relabelled), None);
        }
        let moved = InboxPlaintext {
            entry_id: ENTRY_ID,
            ..plaintext
        };
        assert_eq!(InboxCodec::decode_content(&moved), None);
    }

    /// Half of it would look as if the rest was gone.
    #[test]
    fn a_content_with_something_unreadable_is_refused_as_a_whole() {
        let plaintext = InboxCodec::encode_content(&inbox_content(present("v1")));
        let text = String::from_utf8(plaintext.bytes.clone()).unwrap();
        for (known, unknown) in [
            ("\"is_complete\"", "\"is_new\":1,\"is_complete\""),
            ("\"title\"", "\"colour\":1,\"title\""),
            ("first_day", "first_moon"),
            ("0101", "01"),
        ] {
            assert!(text.contains(known), "{known}");
            let changed = InboxPlaintext {
                bytes: text.replacen(known, unknown, 1).into_bytes(),
                ..plaintext.clone()
            };
            assert_eq!(InboxCodec::decode_content(&changed), None, "{known}");
        }
    }

    #[test]
    fn an_entry_is_the_same_afterwards() {
        for state in states() {
            for source in [sealed_entry(state.clone()).source, EventSource::Unknown] {
                let entry = SealedEntry {
                    source,
                    ..sealed_entry(state.clone())
                };
                let bytes = InboxCodec::encode_entry(&entry);
                assert_eq!(InboxCodec::decode_entry(ENTRY_ID, &bytes), Some(entry));
            }
        }
    }

    #[test]
    fn an_entry_that_does_not_follow_the_format_is_refused() {
        let bytes = InboxCodec::encode_entry(&sealed_entry(present("v1")));
        let longer = [bytes.as_slice(), &[0]].concat();
        let shorter = &bytes[..bytes.len() - 1];
        let mut newer = bytes.clone();
        newer[0] = 9;
        for bytes in [&longer, shorter, &newer, &[]] {
            assert_eq!(InboxCodec::decode_entry(ENTRY_ID, bytes), None);
        }
    }

    /// Other devices have to read it, also with another version of the app.
    #[test]
    fn the_stored_form_never_changes() {
        let entry = SealedEntry {
            ciphertext: vec![5, 6],
            ..sealed_entry(present("v1"))
        };
        let feed = InboxCodec::encode_entry(&entry);
        let expected = [
            &[1][..],
            &crate::feed::test_data::FEED_ID.to_bytes(),
            &[0, 2, b'v', b'1'],
            &[3; 32],
            &[4; 24],
            &[2, 5, 6],
        ];
        assert_eq!(feed, expected.concat());
        let gone = InboxCodec::encode_entry(&SealedEntry {
            source: EventSource::Unknown,
            state: ObjectState::Gone,
            ..entry
        });
        assert_eq!(gone[..3], [0, 1, 3]);
    }

    #[test]
    fn nothing_of_a_content_ends_up_in_a_log() {
        let content = inbox_content(present("v1"));
        let plaintext = InboxCodec::encode_content(&content);
        let logged = format!("{content:?} {plaintext:?}");
        assert!(logged.contains("InboxContent") && logged.contains("InboxPlaintext"));
        assert!(!logged.contains("Exampletown") && !logged.contains("made-up"));
        assert!(!logged.contains("bytes"), "{logged}");
    }
}
