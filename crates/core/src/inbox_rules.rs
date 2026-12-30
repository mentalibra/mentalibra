//! What may leave the inbox.

use std::collections::BTreeSet;

use crate::{
    feed::{ImportBatch, PrivateFeed},
    household::InboxEntryId,
    import_batch_factory::ImportBatchFactory,
    inbox::{
        CurrentEntry, InboxPlaintext, InboxPlan, ObjectState, OpenedInbox, SealedEntry,
        WaitingEntry,
    },
    inbox_content_factory::InboxContentFactory,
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
    /// The version is worked out once more: what an entry says about itself
    /// may be wrong, and the feed may be about other persons by now.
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
            let is_loaded = |batch: &ImportBatch| {
                let content = InboxContentFactory::create(batch);
                content.state == ObjectState::Present(version.clone())
                    && waiting.iter().all(|entry| entry.content == content)
            };
            let batch = waiting
                .first()
                .map(|first| ImportBatchFactory::create(&feed, first.content.clone()));
            match batch {
                _ if is_damaged => plan.outdated.push(feed),
                Some(batch) if is_loaded(&batch) => {
                    let sealed = waiting.iter().map(|entry| entry.sealed.clone());
                    plan.current.push(CurrentEntry {
                        sealed: sealed.collect(),
                        feed,
                        version,
                        batch,
                    });
                }
                None if applied_versions == [version].into() => {}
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

    fn content(title: &str) -> InboxContent {
        let mut content = inbox_content(ObjectState::Gone);
        content.events[0].content.title = title.into();
        InboxContentFactory::create(&ImportBatchFactory::create(&feed(), content))
    }

    fn version_of(content: &InboxContent) -> String {
        match &content.state {
            ObjectState::Present(version) => version.clone(),
            ObjectState::Gone => panic!("the content is there"),
        }
    }

    fn opened(content: InboxContent) -> OpenedEntry {
        OpenedEntry {
            sealed: SealedEntry {
                entry_id: InboxIdentifiers::from_feed(feed().feed_id),
                ..sealed_entry(content.state.clone())
            },
            content,
        }
    }

    fn private_feed(loaded: Option<&str>, applied: &[&str]) -> PrivateFeed {
        PrivateFeed {
            feed: Feed {
                loaded_version: loaded.map(Into::into),
                ..feed()
            },
            applied_versions: applied.iter().map(|&version| version.into()).collect(),
        }
    }

    fn inbox(entries: &[OpenedEntry]) -> OpenedInbox {
        OpenedInbox {
            entries: entries.to_vec(),
            damaged_entry_ids: Vec::new(),
        }
    }

    /// How many entries may be taken over, and how many feeds are outdated.
    fn plan(inbox: &OpenedInbox, private: PrivateFeed) -> (usize, usize) {
        let plan = InboxRules::plan(inbox, vec![private.clone()]);
        for entry in &plan.current {
            assert_eq!(entry.feed, private.feed);
            assert_eq!(Some(&entry.version), private.feed.loaded_version.as_ref());
            assert_eq!(entry.batch.events, content("a").events);
        }
        let current = plan.current.iter().map(|entry| entry.sealed.len());
        (current.sum(), plan.outdated.len())
    }

    const FINE: (usize, usize) = (0, 0);
    const CURRENT: (usize, usize) = (1, 0);
    const OUTDATED: (usize, usize) = (0, 1);

    #[test]
    fn only_the_version_loaded_last_is_taken_over() {
        let one = opened(content("a"));
        let version = version_of(&one.content);
        let v1 = version.as_str();
        let mut elsewhere = one.clone();
        elsewhere.sealed.entry_id = ENTRY_ID;
        let of_one = inbox(&[one.clone(), elsewhere]);
        assert_eq!(plan(&of_one, private_feed(Some(v1), &[])), CURRENT);
        assert_eq!(plan(&of_one, private_feed(Some(v1), &[v1])), CURRENT);
        assert_eq!(plan(&of_one, private_feed(Some("v2"), &[])), OUTDATED);
        // It is being fetched already.
        assert_eq!(plan(&of_one, private_feed(None, &[])), FINE);

        let none = inbox(&[]);
        assert_eq!(plan(&none, private_feed(Some(v1), &[v1])), FINE);
        assert_eq!(plan(&none, private_feed(Some(v1), &[v1, "v2"])), OUTDATED);
        assert_eq!(plan(&none, private_feed(Some(v1), &[])), OUTDATED);
    }

    #[test]
    fn two_entries_count_as_one_only_if_they_are_the_same() {
        let one = opened(content("a"));
        let version = version_of(&one.content);
        let mut again = one.clone();
        again.sealed.ciphertext[0] ^= 1;
        let other = opened(content("b"));
        let mut changed = other.clone();
        changed.content.state = one.content.state.clone();
        for (second, expected) in [(again, (2, 0)), (other, OUTDATED), (changed, OUTDATED)] {
            let private = private_feed(Some(&version), &[]);
            assert_eq!(plan(&inbox(&[one.clone(), second]), private), expected);
        }
    }

    /// Only a changed app does the first two. The third happens if one device
    /// fetches a feed while another one changes it.
    #[test]
    fn an_entry_whose_version_is_wrong_is_fetched_again() {
        let version = version_of(&content("a"));
        let mut relabelled = content("b");
        relabelled.state = present(&version);
        let gone = InboxContent {
            state: ObjectState::Gone,
            ..content("a")
        };
        for content in [relabelled, gone] {
            let private = private_feed(Some(&version), &[]);
            assert_eq!(plan(&inbox(&[opened(content)]), private), OUTDATED);
        }
        let mut private = private_feed(Some(&version), &[]);
        private.feed.person_ids = [crate::household::MemberId::from_bytes([9; 16])].into();
        assert_eq!(plan(&inbox(&[opened(content("a"))]), private), OUTDATED);
    }

    #[test]
    fn a_damaged_entry_is_fetched_again() {
        let one = opened(content("a"));
        let version = version_of(&one.content);
        let damaged = |entry_id, entries: &[OpenedEntry]| OpenedInbox {
            damaged_entry_ids: vec![entry_id],
            ..inbox(entries)
        };
        let private = || private_feed(Some(&version), &[&version]);
        let place = one.sealed.entry_id;
        assert_eq!(plan(&damaged(place, &[one]), private()), OUTDATED);
        assert_eq!(plan(&damaged(place, &[]), private()), OUTDATED);
        assert_eq!(plan(&damaged(ENTRY_ID, &[]), private()), FINE);
        assert_eq!(plan(&damaged(place, &[]), private_feed(None, &[])), FINE);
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
