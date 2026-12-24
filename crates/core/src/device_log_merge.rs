//! Bringing entries into the device log.

use std::collections::BTreeMap;

use crate::device_log::{DeviceLog, EntryId, VerifiedEntry};

#[derive(Debug)]
pub struct DeviceLogMerge;

impl DeviceLogMerge {
    /// Adds every entry of this household whose parents are known. The order
    /// does not matter. The others are left out: they come again with the next
    /// sync. Whether an entry counts is decided later.
    pub fn add(mut log: DeviceLog, entries: impl IntoIterator<Item = VerifiedEntry>) -> DeviceLog {
        let anchor = log.household_anchor;
        let mut ready = Vec::new();
        let mut waiting: BTreeMap<EntryId, Vec<VerifiedEntry>> = BTreeMap::new();
        for entry in entries {
            let is_ours = match entry.entry.household_anchor {
                Some(household) => household == anchor,
                None => entry.entry_id == anchor,
            };
            if is_ours {
                ready.push(entry);
            }
        }
        while let Some(entry) = ready.pop() {
            let mut parents = entry.entry.parents.iter();
            if let Some(missing) = parents.find(|parent| !log.entries.contains_key(parent)) {
                waiting.entry(*missing).or_default().push(entry);
                continue;
            }
            let entry_id = entry.entry_id;
            log.entries.entry(entry_id).or_insert(entry);
            ready.extend(waiting.remove(&entry_id).unwrap_or_default());
        }
        log
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device_log::{LogChange, Ownership},
        log_test_data::{Dice, TestLog, adding, removing},
    };

    fn empty(log: &TestLog) -> DeviceLog {
        DeviceLog {
            household_anchor: log.id(0),
            entries: BTreeMap::new(),
        }
    }

    /// Entries next to each other, combined, and next to each other again.
    fn branched() -> TestLog {
        let mut log = TestLog::with_devices(4);
        let last = log.entries.len() - 1;
        let branches: Vec<usize> = (1..4)
            .map(|device| log.write(device, &[last], removing(&[0])))
            .collect();
        let combined = log.write(1, &branches, LogChange::EntriesCombined);
        log.write(1, &[combined], adding(7, Ownership::OwnDevice));
        log.write(2, &[combined, branches[0]], adding(8, Ownership::OwnDevice));
        log
    }

    #[test]
    fn neither_order_nor_packets_matter() {
        let log = branched();
        let all = log.log();
        assert_eq!(all.entries.len(), log.entries.len());
        for seed in 0..200 {
            let mut dice = Dice(seed);
            let mut entries = log.entries.clone();
            dice.shuffle(&mut entries);
            assert_eq!(DeviceLogMerge::add(empty(&log), entries.clone()), all);
            // In packets, over and over, as with repeated syncs.
            let size = dice.roll(4) + 1;
            let mut merged = empty(&log);
            for _ in 0..entries.len() {
                for packet in entries.chunks(size) {
                    merged = DeviceLogMerge::add(merged, packet.to_vec());
                }
            }
            assert_eq!(merged, all);
        }
    }

    #[test]
    fn entry_without_its_parent_is_left_out_until_the_parent_comes() {
        let log = TestLog::with_devices(4);
        let without_parent = log.part([0, 1, 3]);
        assert_eq!(without_parent.entries.len(), 2);
        let entries = [log.entries[2].clone()];
        let with_parent = DeviceLogMerge::add(without_parent, entries);
        // The late one was not remembered.
        assert_eq!(with_parent.entries.len(), 3);
    }

    #[test]
    fn entries_of_another_household_are_left_out() {
        let log = TestLog::with_devices(2);
        let mut other = TestLog::new();
        other.entries.clear();
        other.write(5, &[], crate::log_test_data::founding(5));
        other.write(5, &[0], adding(6, Ownership::OwnDevice));
        let merged = DeviceLogMerge::add(log.log(), other.entries.clone());
        assert_eq!(merged, log.log());
        // Not even if it names an entry of this household as its parent.
        let mut foreign = log.entries[1].clone();
        foreign.entry_id = other.id(1);
        foreign.entry.household_anchor = Some(other.id(0));
        assert_eq!(DeviceLogMerge::add(log.log(), [foreign]), log.log());
    }

    #[test]
    fn known_entry_is_kept_as_it_is() {
        let log = TestLog::with_devices(2);
        let mut again = log.entries[1].clone();
        again.signed.signature = [9; 64];
        assert_eq!(DeviceLogMerge::add(log.log(), [again]), log.log());
    }
}
