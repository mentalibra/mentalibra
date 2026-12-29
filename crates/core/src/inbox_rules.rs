//! What may leave the inbox.

use std::collections::BTreeSet;

use crate::{
    feed::PrivateFeed,
    household::InboxEntryId,
    inbox::{
        CurrentEntry, InboxPlaintext, InboxPlan, ObjectState, OpenedInbox, SealedEntry,
        WaitingEntry,
    },
    inbox_identifiers::InboxIdentifiers,
};

/// Everything that ever waited stays in the history of every own device. Far
/// more than the most events a feed may have need.
const MAX_BYTES: usize = 2 * 1024 * 1024;

/// Decides about what waits in the inbox.
#[derive(Debug)]
pub struct InboxRules;

impl InboxRules {
    pub const fn is_too_large(plaintext: &InboxPlaintext) -> bool {
        plaintext.bytes.len() > MAX_BYTES
    }

    /// What of the inbox is what the server had last, for each private feed.
    /// Everything else that waits stays: nobody knows which of two versions
    /// is the newer one. Two devices may have sealed the same content.
    ///
    /// A feed is outdated if its events are not surely those of the version
    /// loaded last. Without such a version it is being fetched already.
    pub fn plan(inbox: &OpenedInbox, feeds: Vec<PrivateFeed>) -> InboxPlan {
        let mut plan = InboxPlan::default();
        for private in feeds {
            let PrivateFeed {
                feed,
                applied_versions,
            } = private;
            let Some(version) = feed.loaded_version.clone() else {
                continue;
            };
            let entry_id = InboxIdentifiers::from_feed(feed.feed_id);
            let is_damaged = inbox.damaged_entry_ids.contains(&entry_id);
            let entries = inbox.entries.iter();
            let waiting: Vec<_> = entries
                .filter(|entry| entry.sealed.entry_id == entry_id)
                .collect();
            let loaded = ObjectState::Present(version.clone());
            match waiting[..] {
                [first, ..]
                    if !is_damaged
                        && first.content.state == loaded
                        && waiting.iter().all(|entry| entry.content == first.content) =>
                {
                    let sealed = waiting.iter().map(|entry| entry.sealed.clone());
                    plan.current.push(CurrentEntry {
                        feed,
                        version,
                        content: first.content.clone(),
                        sealed: sealed.collect(),
                    });
                }
                [] if !is_damaged && applied_versions == [version].into() => {}
                _ => plan.outdated.push(feed),
            }
        }
        plan
    }

    /// The files of which nothing waits but exactly what was taken over. The
    /// same version sealed once more is something else: it may be complete
    /// where the first one was not.
    pub fn select_finished(
        waiting: &[WaitingEntry],
        taken_over: &[SealedEntry],
    ) -> BTreeSet<InboxEntryId> {
        let is_taken_over = |entry: &WaitingEntry| {
            let sealed = entry.sealed.as_ref();
            sealed.is_some_and(|sealed| taken_over.contains(sealed))
        };
        let open = waiting.iter().filter(|entry| !is_taken_over(entry));
        let open: BTreeSet<_> = open.map(|entry| entry.entry_id).collect();
        let finished = taken_over.iter().map(|sealed| sealed.entry_id);
        finished
            .filter(|entry_id| !open.contains(entry_id))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        feed::{Feed, test_data::feed},
        inbox::{InboxContent, OpenedEntry, test_data::*},
    };

    fn private_feed(loaded_version: Option<&str>, applied: &[&str]) -> PrivateFeed {
        PrivateFeed {
            feed: Feed {
                loaded_version: loaded_version.map(Into::into),
                ..feed()
            },
            applied_versions: applied.iter().map(|&version| version.into()).collect(),
        }
    }

    fn opened(state: ObjectState) -> OpenedEntry {
        OpenedEntry {
            content: InboxContent {
                href: String::new(),
                ..inbox_content(state.clone())
            },
            sealed: SealedEntry {
                entry_id: InboxIdentifiers::from_feed(feed().feed_id),
                ..sealed_entry(state)
            },
        }
    }

    #[test]
    fn only_the_version_loaded_last_is_taken_over() {
        let inbox = |entries: &[OpenedEntry]| OpenedInbox {
            entries: entries.to_vec(),
            damaged_entry_ids: Vec::new(),
        };
        let one = opened(present("v1"));
        let other = opened(present("v2"));
        let mut elsewhere = one.clone();
        elsewhere.sealed.entry_id = ENTRY_ID;
        let mut damaged = inbox(std::slice::from_ref(&one));
        damaged.damaged_entry_ids = vec![one.sealed.entry_id];
        let all_damaged = OpenedInbox {
            entries: Vec::new(),
            ..damaged.clone()
        };
        let mut other_damaged = inbox(&[]);
        other_damaged.damaged_entry_ids = vec![ENTRY_ID];

        let plan = |inbox: &OpenedInbox, loaded, applied: &[&str]| {
            let plan = InboxRules::plan(inbox, vec![private_feed(loaded, applied)]);
            let current = plan.current.into_iter().map(|entry| {
                assert_eq!(entry.feed.feed_id, feed().feed_id);
                assert_eq!(entry.content, one.content);
                (entry.version, entry.sealed.len())
            });
            (current.collect::<Vec<_>>(), plan.outdated.len())
        };
        let current = (vec![("v1".to_owned(), 1)], 0);
        let mut again = one.clone();
        again.sealed.ciphertext[0] ^= 1;
        let mut incomplete = again.clone();
        incomplete.content.is_complete = false;
        let (fine, outdated) = ((Vec::new(), 0), (Vec::new(), 1));
        let v1 = Some("v1");
        let of_one = inbox(&[one.clone(), elsewhere]);
        assert_eq!(plan(&of_one, v1, &[]), current);
        assert_eq!(plan(&of_one, v1, &["v1"]), current);
        assert_eq!(plan(&of_one, Some("v2"), &[]), outdated);
        assert_eq!(plan(&inbox(&[one.clone(), other]), v1, &[]), outdated);
        let twice = (vec![("v1".to_owned(), 2)], 0);
        assert_eq!(plan(&inbox(&[one.clone(), again]), v1, &[]), twice);
        let different = inbox(&[one.clone(), incomplete]);
        assert_eq!(plan(&different, v1, &[]), outdated);
        let gone = opened(ObjectState::Gone);
        assert_eq!(plan(&inbox(&[gone]), v1, &[]), outdated);
        assert_eq!(plan(&damaged, v1, &["v1"]), outdated);
        assert_eq!(plan(&all_damaged, v1, &["v1"]), outdated);
        assert_eq!(plan(&other_damaged, v1, &["v1"]), fine);
        assert_eq!(plan(&inbox(&[]), v1, &["v1"]), fine);
        assert_eq!(plan(&inbox(&[]), v1, &["v1", "v2"]), outdated);
        assert_eq!(plan(&inbox(&[]), v1, &[]), outdated);
        // It is being fetched already.
        assert_eq!(plan(&all_damaged, None, &[]), fine);
        assert_eq!(plan(&of_one, None, &[]), fine);
    }

    #[test]
    fn a_content_has_at_most_two_megabytes() {
        let of = |length| {
            let mut plaintext =
                crate::inbox_codec::InboxCodec::encode_content(&inbox_content(present("v1")));
            plaintext.bytes = vec![0; length];
            InboxRules::is_too_large(&plaintext)
        };
        assert!(!of(2_097_152));
        assert!(of(2_097_153));
    }

    fn waiting(sealed: &SealedEntry) -> WaitingEntry {
        WaitingEntry {
            entry_id: sealed.entry_id,
            sealed: Some(sealed.clone()),
        }
    }

    #[test]
    fn a_file_is_finished_once_all_of_it_was_taken_over() {
        let one = sealed_entry(present("v1"));
        let other = sealed_entry(ObjectState::Gone);
        let mut again = one.clone();
        again.ciphertext[0] ^= 1;
        let unreadable = WaitingEntry {
            entry_id: ENTRY_ID,
            sealed: None,
        };
        let finished = [ENTRY_ID].into();
        let select = InboxRules::select_finished;
        let taken_over = [one.clone()];
        assert_eq!(select(&[waiting(&one)], &taken_over), finished);
        assert_eq!(select(&[waiting(&one)], &[]), [].into());
        assert_eq!(select(&[waiting(&again)], &taken_over), [].into());
        for more in [waiting(&other), waiting(&again), unreadable] {
            assert_eq!(select(&[waiting(&one), more], &taken_over), [].into());
        }
        let both = [one.clone(), other.clone()];
        let waiting_both = [waiting(&one), waiting(&other)];
        assert_eq!(select(&waiting_both, &both), finished);
    }

    #[test]
    fn another_file_does_not_hold_it_up() {
        let one = sealed_entry(present("v1"));
        let mut elsewhere = one.clone();
        elsewhere.entry_id = InboxEntryId::from_bytes([0x1f; 16]);
        let waiting = [waiting(&one), waiting(&elsewhere)];
        let finished = InboxRules::select_finished(&waiting, &[one]);
        assert_eq!(finished, [ENTRY_ID].into());
    }
}
