//! The order in which entries of the device log are read and sent.

use std::collections::{BTreeSet, HashMap};

use crate::device_log::{DeviceLog, EntryId};

#[derive(Debug)]
pub struct DeviceLogOrder;

impl DeviceLogOrder {
    /// Every entry after its parents. Where that leaves a choice, the smaller
    /// identifier comes first, so that every device gets the same order.
    pub fn sort(log: &DeviceLog) -> Vec<EntryId> {
        let mut children: HashMap<EntryId, Vec<EntryId>> = HashMap::new();
        let mut missing: HashMap<EntryId, usize> = HashMap::new();
        let mut ready = BTreeSet::new();
        for (entry_id, entry) in &log.entries {
            let parents = &entry.entry.parents;
            missing.insert(*entry_id, parents.len());
            for parent in parents {
                children.entry(*parent).or_default().push(*entry_id);
            }
            if parents.is_empty() {
                ready.insert(*entry_id);
            }
        }
        let mut order = Vec::with_capacity(log.entries.len());
        while !ready.is_empty() {
            for entry_id in std::mem::take(&mut ready) {
                order.push(entry_id);
                for child in children.remove(&entry_id).unwrap_or_default() {
                    let count = missing.get_mut(&child).expect("every entry was counted");
                    *count -= 1;
                    if *count == 0 {
                        ready.insert(child);
                    }
                }
            }
        }
        order
    }

    /// The entries nobody named as a parent yet.
    pub fn find_last(log: &DeviceLog) -> Vec<EntryId> {
        let entries = log.entries.values();
        let parents: BTreeSet<EntryId> = entries
            .flat_map(|entry| entry.entry.parents.iter().copied())
            .collect();
        let ids = log.entries.keys().copied();
        ids.filter(|entry_id| !parents.contains(entry_id)).collect()
    }

    /// These entries and everything their authors knew. `None` if one of them
    /// is not in the log.
    pub fn collect_history(log: &DeviceLog, last: &[EntryId]) -> Option<BTreeSet<EntryId>> {
        let mut history = BTreeSet::new();
        let mut open = last.to_vec();
        while let Some(entry_id) = open.pop() {
            let entry = log.entries.get(&entry_id)?;
            if history.insert(entry_id) {
                open.extend(&entry.entry.parents);
            }
        }
        Some(history)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_test_data::{TestLog, removing};

    #[test]
    fn parents_come_first_and_then_smaller_identifiers() {
        let mut log = TestLog::with_devices(4);
        let sides: Vec<usize> = (1..4)
            .map(|device| log.write(device, &[3], removing(&[0])))
            .collect();
        log.write(1, &sides, crate::device_log::LogChange::EntriesCombined);
        let mut expected: Vec<EntryId> = (0..8).map(|at| log.id(at)).collect();
        expected[4..7].sort();
        assert_eq!(DeviceLogOrder::sort(&log.log()), expected);
    }

    #[test]
    fn the_history_of_an_entry_holds_whatever_its_author_knew() {
        let mut log = TestLog::with_devices(3);
        let one = log.write(1, &[2], removing(&[0]));
        let other = log.write(2, &[1], removing(&[0]));
        let ids = |numbers: &[usize]| -> Vec<EntryId> {
            let mut ids: Vec<EntryId> = numbers.iter().map(|at| log.id(*at)).collect();
            ids.sort();
            ids
        };
        let history = |last: &[usize]| {
            let history = DeviceLogOrder::collect_history(&log.log(), &ids(last))?;
            Some(history.into_iter().collect::<Vec<_>>())
        };
        assert_eq!(history(&[other]), Some(ids(&[0, 1, other])));
        assert_eq!(history(&[one, other]), Some(ids(&[0, 1, 2, one, other])));
        assert_eq!(DeviceLogOrder::find_last(&log.log()), ids(&[one, other]));
        let foreign = [log.id(0), EntryId([9; 32])];
        assert_eq!(DeviceLogOrder::collect_history(&log.log(), &foreign), None);
    }
}
