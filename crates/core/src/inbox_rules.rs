//! What may leave the inbox.

use std::collections::BTreeSet;

use crate::{
    household::InboxEntryId,
    inbox::{SealedEntry, WaitingEntry},
};

/// Decides about what waits in the inbox.
#[derive(Debug)]
pub struct InboxRules;

impl InboxRules {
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
    use crate::inbox::{ObjectState, test_data::*};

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
