//! Bounds for the sync messages of another device.

use automerge::sync::{BloomFilter, Message};

/// Automerge itself writes 7.
const MAX_PROBES: u32 = 64;

/// Automerge itself sends one.
const MAX_SUMMARIES: usize = 16;

/// Keeps messages within the bounds of what Automerge itself writes.
#[derive(Debug)]
pub struct SyncMessageRules;

impl SyncMessageRules {
    /// Whether everything the sender claims to have is within these bounds.
    pub fn is_usable(message: &Message) -> bool {
        message.have.len() <= MAX_SUMMARIES
            && message
                .have
                .iter()
                .all(|have| is_filter_usable(&have.bloom))
    }
}

/// A filter starts with its number of entries, the bits for each of them and
/// the probes. One without entries is written as nothing.
fn is_filter_usable(filter: &BloomFilter) -> bool {
    let bytes = filter.to_bytes();
    if bytes.is_empty() {
        return true;
    }
    match postcard::from_bytes::<(u32, u32, u32)>(&bytes) {
        Ok((_, bits_per_entry, probes)) => bits_per_entry > 0 && probes <= MAX_PROBES,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use automerge::{
        AutoCommit, ROOT,
        sync::{Have, State, SyncDoc},
        transaction::Transactable,
    };

    use super::*;

    fn filter(bytes: &[u8]) -> BloomFilter {
        BloomFilter::try_from(bytes).unwrap()
    }

    fn message(filters: Vec<BloomFilter>) -> Message {
        let mut document = AutoCommit::new();
        document.put(ROOT, "entry", "milk").unwrap();
        let first = document.sync().generate_sync_message(&mut State::new());
        let mut message = first.unwrap();
        let have = filters.into_iter().map(|bloom| Have {
            last_sync: Vec::new(),
            bloom,
        });
        message.have = have.collect();
        message
    }

    #[test]
    fn messages_of_automerge_are_usable() {
        let mut document = AutoCommit::new();
        for number in 0..300 {
            document.put(ROOT, "number", number).unwrap();
            document.commit();
        }
        let first = document.sync().generate_sync_message(&mut State::new());
        let first = first.unwrap();
        assert!(!first.have[0].bloom.to_bytes().is_empty());
        assert!(SyncMessageRules::is_usable(&first));
        assert!(SyncMessageRules::is_usable(&message(vec![
            BloomFilter::default()
        ])));
    }

    #[test]
    fn a_filter_stays_within_bounds() {
        let cases: [(&[u8], bool); 4] = [
            (&[1, 1, 7, 0], true),
            (&[1, 0, 7], false),
            (&[1, 8, 64, 0], true),
            (&[1, 8, 65, 0], false),
        ];
        for (bytes, is_usable) in cases {
            let checked = message(vec![filter(bytes)]);
            assert_eq!(
                SyncMessageRules::is_usable(&checked),
                is_usable,
                "{bytes:?}"
            );
            // One good filter does not make up for a bad one.
            let checked = message(vec![BloomFilter::default(), filter(bytes)]);
            assert_eq!(
                SyncMessageRules::is_usable(&checked),
                is_usable,
                "{bytes:?}"
            );
        }
    }

    #[test]
    fn only_so_many_summaries_are_usable() {
        let summaries = |count| message(vec![BloomFilter::default(); count]);
        assert!(SyncMessageRules::is_usable(&summaries(MAX_SUMMARIES)));
        assert!(!SyncMessageRules::is_usable(&summaries(MAX_SUMMARIES + 1)));
    }
}
